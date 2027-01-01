use std::sync::Arc;
use std::time::{Duration, Instant};

use metrics::{counter, histogram};
use mimir::{lables, names};
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, instrument, warn, Instrument};

use super::inbox::{mark_processed_tx, InboxMessage, InboxStore};
use super::pipeline::{ProjectError, Projector};
use super::retry::{RetryDecision, RetryPolicy};
use crate::core::inbox::model::FailureUpdate;
use crate::core::inbox::postgres::mark_processed_bulk_tx;
use crate::error::Error;

#[derive(Debug, Clone)]
pub struct ProcessorConfig {
    pub batch_size: i64,
    /// Must exceed the worst-case time to process one batch.
    pub lease: Duration,
    /// Sleep when the inbox has nothing due.
    pub poll_interval: Duration,
}

impl Default for ProcessorConfig {
    fn default() -> Self {
        Self {
            batch_size: 100,
            lease: Duration::from_secs(60),
            poll_interval: Duration::from_millis(500),
        }
    }
}

#[derive(Debug)]
enum Failure {
    Project(ProjectError),
    LeaseLost,
}
enum BulkOutcome {
    Processed,
    LeaseLost,
    Failed(ProjectError),
}

pub struct Processor {
    pool: PgPool,
    store: Arc<dyn InboxStore>,
    projector: Arc<dyn Projector>,
    retry: RetryPolicy,
    source: String,    // pipeline name == inbox_messages.source
    worker_id: String, // unique per task, stored in locked_by
    cfg: ProcessorConfig,
}

impl Processor {
    pub fn new(
        pool: PgPool,
        store: Arc<dyn InboxStore>,
        projector: Arc<dyn Projector>,
        retry: RetryPolicy,
        source: impl Into<String>,
        worker_id: impl Into<String>,
        cfg: ProcessorConfig,
    ) -> Self {
        Self {
            pool,
            store,
            projector,
            retry,
            source: source.into(),
            worker_id: worker_id.into(),
            cfg,
        }
    }

    pub async fn run(self, shutdown: CancellationToken) {
        info!(source = %self.source, worker = %self.worker_id, "processor started");

        let started_at = Instant::now();
        let mut total_processed: u64 = 0;

        let bulk = self.projector.bulk_project_supported().await;
        info!(source = %self.source, worker = %self.worker_id, bulk, "projection mode");

        while !shutdown.is_cancelled() {
            let batch = match self
                .store
                .claim_batch(
                    &self.source,
                    &self.worker_id,
                    self.cfg.batch_size,
                    self.cfg.lease,
                )
                .instrument(tracing::info_span!(
                    "inbox.claim_batch",
                    source = %self.source,
                    worker = %self.worker_id,
                    batch_size = self.cfg.batch_size,
                ))
                .await
            {
                Ok(b) => b,
                Err(e) => {
                    counter!(
                        names::MUNINN_DATABASE_ERRORS,
                        lables::PIPELINE => self.source.clone()
                    )
                    .increment(1);
                    error!(source = %self.source, worker = %self.worker_id, error = %e, "claim failed");
                    sleep_or_cancel(&shutdown, Duration::from_secs(2)).await;
                    continue;
                }
            };

            if batch.is_empty() {
                sleep_or_cancel(&shutdown, self.cfg.poll_interval).await;
                continue;
            }

            let batch_len = batch.len();
            let batch_span = tracing::info_span!(
                "inbox.process_batch",
                source = %self.source,
                worker = %self.worker_id,
                claimed = batch_len,
                bulk,
            );

            let batch_processed = async {
                if bulk {
                    self.process_bulk(&batch).await
                } else {
                    let batch_started = Instant::now();

                    let mut failures = Vec::new();
                    for msg in batch {
                        failures.extend(self.process_one(&msg).await);
                    }
                    self.flush_failures(&failures).await;
                    let elapsed = batch_started.elapsed();
                    let msgs_per_sec = throughput_per_sec(batch_len, elapsed);
                    info!(
                        source = %self.source,
                        worker = %self.worker_id,
                        bulk = false,
                        claimed = batch_len,
                        elapsed_ms = elapsed.as_millis() as u64,
                        msgs_per_sec,
                        "batch throughput"
                    );
                    batch_len as u64
                }
            }
            .instrument(batch_span)
            .await;

            total_processed += batch_processed;
        }

        let total_elapsed = started_at.elapsed();
        let avg_msgs_per_sec = throughput_per_sec(total_processed as usize, total_elapsed);
        info!(
            source = %self.source,
            worker = %self.worker_id,
            total_processed,
            elapsed_secs = total_elapsed.as_secs_f64(),
            avg_msgs_per_sec,
            "processor stopped"
        );
    }

    /// Fast path: one tx for the whole batch. On any infrastructure error
    /// the tx is rolled back and we fall back to per-message processing.
    async fn process_bulk(&self, batch: &[InboxMessage]) -> u64 {
        let started = Instant::now();
        let batch_len = batch.len();

        let outcomes = match self.run_bulk_tx(batch).await {
            Ok(o) => o,
            Err(e) => {
                warn!(
                    source = %self.source,
                    worker = %self.worker_id,
                    error = %e,
                    claimed = batch_len,
                    "bulk path failed, falling back to per-message"
                );
                counter!(
                    names::MUNINN_MESSAGES_OUTCOME,
                    lables::PIPELINE => self.source.clone(),
                    lables::OUTCOME => "bulk_fallback"
                )
                .increment(1);
                for msg in batch {
                    self.process_one(msg).await;
                }
                let elapsed = started.elapsed();
                let msgs_per_sec = throughput_per_sec(batch_len, elapsed);
                info!(
                    source = %self.source,
                    worker = %self.worker_id,
                    bulk = true,
                    fallback = true,
                    claimed = batch_len,
                    elapsed_ms = elapsed.as_millis() as u64,
                    msgs_per_sec,
                    "batch throughput"
                );
                return batch_len as u64;
            }
        };

        // Tx is committed; record per-message outcomes.
        let elapsed = started.elapsed();
        let per_msg = elapsed.as_secs_f64() / batch_len as f64;
        let mut processed_count: u64 = 0;
        let mut lease_lost_count: u64 = 0;
        let mut failed_count: u64 = 0;
        let mut failures = Vec::new();
        for (msg, outcome) in batch.iter().zip(outcomes) {
            match outcome {
                BulkOutcome::Processed => {
                    processed_count += 1;
                    counter!(
                        names::MUNINN_MESSAGES_PROCESSED,
                        lables::PIPELINE => self.source.clone()
                    )
                    .increment(1);
                    counter!(
                        names::MUNINN_MESSAGES_OUTCOME,
                        lables::PIPELINE => self.source.clone(),
                        lables::OUTCOME => "processed"
                    )
                    .increment(1);
                }
                BulkOutcome::LeaseLost => {
                    lease_lost_count += 1;
                    counter!(
                        names::MUNINN_MESSAGES_OUTCOME,
                        lables::PIPELINE => self.source.clone(),
                        lables::OUTCOME => "lease_lost"
                    )
                    .increment(1);
                    warn!(
                        source = %self.source,
                        worker = %self.worker_id,
                        inbox_id = msg.id,
                        "lease lost, another worker owns this row"
                    );
                }
                BulkOutcome::Failed(e) => {
                    failed_count += 1;
                    failures.push(self.classify(msg, e));
                }
            }
            histogram!(
                names::MUNINN_MESSAGES_PROCESSING_DURATION,
                lables::PIPELINE => self.source.clone()
            )
            .record(per_msg);
        }
        self.flush_failures(&failures).await;

        let msgs_per_sec = throughput_per_sec(batch_len, elapsed);
        let processed_per_sec = throughput_per_sec(processed_count as usize, elapsed);
        info!(
            source = %self.source,
            worker = %self.worker_id,
            bulk = true,
            claimed = batch_len,
            processed = processed_count,
            lease_lost = lease_lost_count,
            failed = failed_count,
            elapsed_ms = elapsed.as_millis() as u64,
            msgs_per_sec,
            processed_per_sec,
            "batch throughput"
        );

        processed_count
    }

    async fn run_bulk_tx(&self, batch: &[InboxMessage]) -> anyhow::Result<Vec<BulkOutcome>> {
        let mut tx = self.pool.begin().await?;

        let results = self.projector.project_bulk(&mut tx, batch).await?;
        if results.len() != batch.len() {
            anyhow::bail!(
                "project_bulk returned {} results for {} messages",
                results.len(),
                batch.len()
            );
        }

        // Only rows whose projection succeeded get marked processed.
        let ok_ids: Vec<i64> = batch
            .iter()
            .zip(&results)
            .filter(|(_, r)| r.is_ok())
            .map(|(m, _)| m.id)
            .collect();

        let marked = mark_processed_bulk_tx(&mut tx, &ok_ids).await?;

        let outcomes = batch
            .iter()
            .zip(results)
            .map(|(msg, res)| match res {
                Ok(()) if marked.contains(&msg.id) => BulkOutcome::Processed,
                Ok(()) => BulkOutcome::LeaseLost,
                Err(e) => BulkOutcome::Failed(e),
            })
            .collect();

        tx.commit().await?;
        Ok(outcomes)
    }

    #[instrument(
        skip(self, msg),
        fields(
            source = %self.source,
            worker = %self.worker_id,
            inbox_id = msg.id,
            attempts = msg.attempts,
            deferrals = msg.deferrals,
            outcome = tracing::field::Empty,
        )
    )]
    async fn process_one(&self, msg: &InboxMessage) -> Option<FailureUpdate> {
        let span = tracing::Span::current();
        let started = Instant::now();
        match self.run_tx(msg).await {
            Ok(()) => {
                span.record("outcome", "processed");
                counter!(
                    names::MUNINN_MESSAGES_PROCESSED,
                    lables::PIPELINE => self.source.clone()
                )
                .increment(1);
                counter!(
                    names::MUNINN_MESSAGES_OUTCOME,
                    lables::PIPELINE => self.source.clone(),
                    lables::OUTCOME => "processed"
                )
                .increment(1);
                histogram!(
                    names::MUNINN_MESSAGES_PROCESSING_DURATION,
                    lables::PIPELINE => self.source.clone()
                )
                .record(started.elapsed().as_secs_f64());
            }
            Err(Failure::LeaseLost) => {
                span.record("outcome", "lease_lost");
                counter!(
                    names::MUNINN_MESSAGES_OUTCOME,
                    lables::PIPELINE => self.source.clone(),
                    lables::OUTCOME => "lease_lost"
                )
                .increment(1);
                histogram!(
                    names::MUNINN_MESSAGES_PROCESSING_DURATION,
                    lables::PIPELINE => self.source.clone()
                )
                .record(started.elapsed().as_secs_f64());
                warn!("lease lost, another worker owns this row");
            }
            Err(Failure::Project(e)) => {
                let update = self.classify(msg, e);
                histogram!(
                    names::MUNINN_MESSAGES_PROCESSING_DURATION,
                    lables::PIPELINE => self.source.clone()
                )
                .record(started.elapsed().as_secs_f64());
                return Some(update);
            }
        }
        return None;
    }

    /// BEGIN -> project -> mark processed -> COMMIT.
    /// Any early return drops `tx`, which rolls it back.
    #[instrument(skip(self, msg), level = "info", err(Debug))]
    async fn run_tx(&self, msg: &InboxMessage) -> Result<(), Failure> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| Failure::Project(e.into()))?;

        self.projector
            .project(&mut tx, msg)
            .await
            .map_err(Failure::Project)?;

        match mark_processed_tx(&mut tx, msg.id).await {
            Ok(()) => {}
            Err(Error::LeaseLost(_)) => return Err(Failure::LeaseLost),
            Err(e) => return Err(Failure::Project(e.into())),
        }

        tx.commit().await.map_err(|e| Failure::Project(e.into()))?;
        Ok(())
    }

    fn classify(&self, msg: &InboxMessage, err: ProjectError) -> FailureUpdate {
        let mut u = FailureUpdate {
            id: msg.id,
            status: "pending",
            attempts_inc: 0,
            deferrals_inc: 0,
            available_at: None,
            error: String::new(),
        };
        let (kind, error) = match err {
            ProjectError::Transient(e) => match self.retry.on_failure(msg.attempts) {
                RetryDecision::RetryAt(at) => {
                    u.attempts_inc = 1;
                    u.available_at = Some(at);
                    ("retry", e.to_string())
                }
                RetryDecision::GiveUp => {
                    u.status = "failed";
                    ("failed", e.to_string())
                }
            },
            ProjectError::Defer(e) => match self.retry.on_defer(msg.deferrals) {
                RetryDecision::RetryAt(at) => {
                    u.deferrals_inc = 1;
                    u.available_at = Some(at);
                    ("deferred", e.to_string())
                }
                RetryDecision::GiveUp => {
                    u.status = "failed";
                    ("failed", e.to_string())
                }
            },
            ProjectError::Invalid(e) => {
                u.status = "quarantined";
                ("quarantined", e.to_string())
            }
        };
        debug!(inbox_id = msg.id, outcome = kind, error = %error, "projection failed");
        counter!(
            names::MUNINN_MESSAGES_OUTCOME,
            lables::PIPELINE => self.source.clone(),
            lables::OUTCOME => kind
        )
        .increment(1);
        u.error = error;
        u
    }

    async fn flush_failures(&self, updates: &[FailureUpdate]) {
        if updates.is_empty() {
            return;
        }
        match self.store.apply_failures(updates).await {
            Ok(n) => warn!(
                failures = updates.len(),
                recorded = n,
                "recorded batch failures"
            ),
            Err(e) => {
                counter!(
                    names::MUNINN_DATABASE_ERRORS,
                    lables::PIPELINE => self.source.clone()
                )
                .increment(1);
                error!(error = %e, count = updates.len(), "could not record failures");
            }
        }
    }
}

fn throughput_per_sec(count: usize, elapsed: Duration) -> f64 {
    let secs = elapsed.as_secs_f64();
    if secs > 0.0 {
        count as f64 / secs
    } else {
        0.0
    }
}

/// Returns expired leases to `pending`. Run one per service, not per pipeline.
pub async fn run_reaper(
    store: Arc<dyn InboxStore>,
    interval: Duration,
    max_attempts: i32,
    shutdown: CancellationToken,
) {
    while !shutdown.is_cancelled() {
        sleep_or_cancel(&shutdown, interval).await;
        match store.reap_stale(max_attempts).await {
            Ok(0) => {}
            Ok(n) => warn!(reaped = n, "recovered stale inbox leases"),
            Err(e) => error!(error = %e, "reaper failed"),
        }
    }
}

async fn sleep_or_cancel(shutdown: &CancellationToken, d: Duration) {
    tokio::select! {
        _ = shutdown.cancelled() => {}
        _ = tokio::time::sleep(d) => {}
    }
}
