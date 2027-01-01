use std::{
    collections::{HashMap, HashSet},
    str::FromStr,
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use iam_contracts::{destination_delivery::DeliveryRequest, stream_kind, topology::DestinationRouter};
use metrics::gauge;
use mimir::names::METRIC_ACTIVE_WORKERS;
use streamforge::{traits::Queue, Delivery, Message};
use tokio::{
    sync::mpsc::{self, error::TrySendError},
    task::{JoinHandle, JoinSet},
};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn, Instrument, Span};
use uuid::Uuid;

use crate::{
    application::{
        delivery::service::DeliveryService, worker::{runner::{WorkerChannels, WorkerCommand, WorkerRunner, WorkerTask}, util::{ScanState, fetch_deliveries}},
    }, config::worker::{AssignmentWorkerMapping, DeliveryWorkerConfig}, platform::redis::DeliveryStore,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeliveryAssignment {
    pub stream: String,
}

#[derive(Debug, Clone)]
pub enum DeliveryReport {
    Idle { worker_id: Uuid, idle_passes: u32 },
}

pub struct DeliveryRequestResult {
    delivery_id: String,
    result_stream: Arc<String>,
    outcome: Vec<u8>,
    retry: Option<(Arc<String>, DeliveryRequest, i64)>, // key, request, score
}

/// Everything a delivery worker needs, bundled so the master can spawn workers.
#[derive(Clone)]
pub struct DeliveryWorkerDeps {
    pub queue: Arc<dyn Queue>,
    pub delivery_service: Arc<DeliveryService>,
    pub delivery_store: Arc<DeliveryStore>,
    pub destination_router: Arc<DestinationRouter>,
    pub config: Arc<DeliveryWorkerConfig>,
}

pub struct DeliveryWorker {
    id: Uuid,
    consumer_name: String,
    queue: Arc<dyn Queue>,
    delivery_service: Arc<DeliveryService>,
    delivery_store: Arc<DeliveryStore>,
    config: Arc<DeliveryWorkerConfig>,
    pub destination_router: Arc<DestinationRouter>,
    token: CancellationToken,
    scans: HashMap<String, ScanState>,
}

pub struct DeliveryWorkerHandle {
    pub id: Uuid,
    cmd_tx: mpsc::Sender<WorkerCommand<DeliveryAssignment>>,
    token: CancellationToken,
    handle: JoinHandle<()>,
}

impl DeliveryWorkerHandle {
    pub fn spawn(
        id: Uuid,
        deps: &DeliveryWorkerDeps,
        report_tx: mpsc::Sender<DeliveryReport>,
        channel_cap: usize,
        token: CancellationToken,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel(channel_cap);
        let idle_sleep = Duration::from_secs(deps.config.idle_interval_secs);
        let consumer_name = format!("{}_{}", deps.config.consumer_name_prefix, id);
        let group = stream_kind::groups::DELIVERY_WORKER;

        let worker = DeliveryWorker {
            id,
            consumer_name: consumer_name.clone(),
            queue: deps.queue.clone(),
            delivery_service: deps.delivery_service.clone(),
            delivery_store: deps.delivery_store.clone(),
            destination_router: deps.destination_router.clone(),
            config: deps.config.clone(),
            token: token.clone(),
            scans:HashMap::new()
        };

        let channels = WorkerChannels { cmd_rx, report_tx };
        let task_token = token.clone();

        let handle = tokio::spawn(async move {
            info!(
                worker_id = %id,
                group = %group,
                consumer = %consumer_name,
                "Delivery worker started"
            );

            WorkerRunner::new(worker, channels, idle_sleep, task_token)
                .run()
                .await;

            info!(
                worker_id = %id,
                group = %group,
                consumer = %consumer_name,
                "Delivery worker stopped"
            );
        });

        Self {
            id,
            cmd_tx,
            token,
            handle,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.handle.is_finished()
    }

    /// Awaits a worker that has already finished and logs a panic/cancel error.
    pub async fn reap(self) {
        if let Err(err) = self.handle.await {
            warn!(
                worker_id = %self.id,
                error = %err,
                "Delivery worker join failed"
            );
        }
    }

    pub async fn shutdown_until(self, deadline: Instant) {
        self.token.cancel();
        let id = self.id;
        let mut handle = self.handle;
        let remaining = deadline.saturating_duration_since(Instant::now());
        match tokio::time::timeout(remaining, &mut handle).await {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                warn!(worker_id = %id, error = %err, "Delivery worker join failed");
            }
            Err(_) => {
                warn!(worker_id = %id, "Delivery worker exceeded shutdown deadline; aborting");
                handle.abort();
                if let Err(err) = handle.await {
                    if !err.is_cancelled() {
                        warn!(worker_id = %id, error = %err, "Delivery worker abort join failed");
                    }
                }
            }
        }
    }

    /// Signals cancellation, waits up to `timeout`, then aborts the task.
    pub async fn shutdown(self, timeout: Duration) {
        self.shutdown_until(Instant::now() + timeout).await;
    }
}

#[async_trait]
impl WorkerTask for DeliveryWorker {
    type Assignment = DeliveryAssignment;
    type Report = DeliveryReport;

    async fn step(&mut self, assignment: &Self::Assignment) -> Result<bool, anyhow::Error> {
        let batch_span = tracing::info_span!(
            "delivery.process_batch",
            worker_id = %self.id,
            stream= %&assignment.stream,
            consumer = %self.consumer_name,
            acked = tracing::field::Empty,
            batch_size = tracing::field::Empty,
        );

        let queue = self.queue.clone();
        let delivery_service = self.delivery_service.clone();
        let delivery_store = self.delivery_store.clone();
        let config = self.config.clone();
        let token = self.token.clone();
        let consumer_name = self.consumer_name.clone();

        async move {
            // ensure that group exist
            queue
                .ensure_group(&assignment.stream, stream_kind::StreamKind::DestinationDeliveries)
                .await
                .map_err(|err| {
                    anyhow::anyhow!(
                        "failed to ensure consumer group for stream {}: {err}",
                        assignment.stream
                    )
                })?;
                let deliveries = fetch_deliveries(
                queue.as_ref(),
                &mut self.scans,
                &assignment.stream,
                stream_kind::groups::DELIVERY_WORKER,
                consumer_name.as_str(),
                config.batch_size,
            )
            .await?;

            Span::current().record("batch_size", deliveries.len());

            if deliveries.is_empty() {
                return Ok(false);
            }

            let mut join_set = JoinSet::new();
            let mut invalid_deliveries_by_tenant_destination: HashMap<
                (Uuid, Uuid),
                Vec<&Delivery>,
            > = HashMap::new();
            let mut ack_ids = Vec::with_capacity(deliveries.len());
            let (delivery_requests_by_tenant_destination, request_id_to_delivery_id) =
                deliveries.iter().fold(
                    (HashMap::<(Uuid, Uuid), Vec<_>>::new(), HashMap::new()),
                    |(
                        mut delivery_requests_by_tenant_destination,
                        mut request_id_to_delivery_id,
                    ),
                     delivery| {
                        match serde_json::from_slice::<DeliveryRequest>(&delivery.message.payload) {
                            Ok(request) => {
                                request_id_to_delivery_id
                                    .insert(request.delivery_id, delivery.delivery_id.clone());
                                delivery_requests_by_tenant_destination
                                    .entry((request.tenant_id, request.destination_id))
                                    .or_default()
                                    .push(request);
                            }
                            Err(err) => {
                                warn!(
                                    queue_message_id = %delivery.delivery_id,
                                    error = %err,
                                    "Invalid delivery request"
                                );
                                // in case of error we will be reading the tenant and destination ids from headers
                                let tenant_id = Uuid::from_str(
                                    delivery
                                        .message
                                        .headers
                                        .get("tenant_id")
                                        .expect(
                                            "tennat_id will always be there in published events",
                                        )
                                        .as_str(),
                                )
                                .expect("This should be valid UUid");
                                let destination_id = Uuid::from_str(
                                    delivery
                                        .message
                                        .headers
                                        .get("destination_id")
                                        .expect("topic_id will always be there in published events")
                                        .as_str(),
                                )
                                .expect("This should be Uuid");
                                invalid_deliveries_by_tenant_destination
                                    .entry((tenant_id, destination_id))
                                    .or_default()
                                    .push(delivery);
                            }
                        };
                        (
                            delivery_requests_by_tenant_destination,
                            request_id_to_delivery_id,
                        )
                    },
                );
            for ((tenant_id, destination_id), requests) in delivery_requests_by_tenant_destination {
                let result_stream = Arc::new(self.destination_router.destination_outcomes_stream_key(tenant_id, destination_id)?);
                let retry_set_key = Arc::new(self.destination_router.destination_retry_set_key(tenant_id, destination_id)?);
                // Unstarted deliveries remain pending if shutdown is requested.
                // Tasks already started are joined below before their IDs are ACKed.
                if token.is_cancelled() {
                    break;
                }
                for request in requests {
                    let delivery_id = request_id_to_delivery_id
                        .get(&request.delivery_id)
                        .expect("Will be there")
                        .clone();
                    let delivery_service = delivery_service.clone();
                    let result_stream = result_stream.clone();
                    let retry_set_key = retry_set_key.clone();

                    join_set.spawn(async move {
                        let outcome = delivery_service
                            .execute_delivery(request.clone())
                            .await
                            .map_err(|err| anyhow::anyhow!("execute_delivery failed: {err}"))?;

                        let payload = serde_json::to_vec(&outcome)
                            .map_err(|err| anyhow::anyhow!("serialize outcome failed: {err}"))?;
                        let retry = outcome.will_retry.then(||{
                            let retry_at = outcome.next_attempt_at.unwrap_or_else(||{
                                chrono::Utc::now()+chrono::Duration::seconds(5)
                            });
                            let mut retry_request = request;
                            retry_request.curr_attempt = Some(outcome.attempt + 1);
                            (retry_set_key,retry_request,retry_at.timestamp_millis())
                        });
                        Ok::<DeliveryRequestResult, anyhow::Error>(DeliveryRequestResult {
                            delivery_id,
                            result_stream,
                            outcome: payload,
                            retry,
                        })
                    });
                }
            }

            // Invalid payloads are ACKed only after they have been copied to
            // the destination DLQ successfully.
            for ((tenant_id, destination_id), invalid_deliveries) in
                invalid_deliveries_by_tenant_destination
            {

                let dlq_key = self.destination_router.destination_dlq_stream_key(tenant_id, destination_id)?;

                if let Err(err) = queue
                    .publish_batch(
                        invalid_deliveries
                            .iter()
                            .map(|delivery| (dlq_key.as_str(), delivery.message.clone()))
                            .collect(),
                    )
                    .await
                {
                    error!("skipping dlq ack: failed to publish invalid delivery requests to DLQ: {err}");
                    continue;
                }
                ack_ids.extend(
                    invalid_deliveries
                        .into_iter()
                        .map(|d| d.delivery_id.clone()),
                );
            }

            let mut tasks_failed = 0usize;

            while let Some(first) = join_set.join_next().await {
                // grab whatever else has already finished, up to 500
                let mut results = vec![first];
                while results.len() < (self.config.batch_size/3) {
                    let Some(next) = join_set.try_join_next() else { break };
                    results.push(next);
                }

                let mut done = Vec::with_capacity(results.len());
                for result in results {
                    match result {
                        Ok(Ok(c)) => done.push(c),
                        Ok(Err(_)) => { tasks_failed += 1; }
                        Err(err) => { tasks_failed += 1; warn!(error = %err, "Delivery task panicked"); }
                    }
                }

                // retries first, so an outcome never promises a retry that wasn't stored
                let retries: Vec<_> = done.iter().filter_map(|c| c.retry.as_ref()).collect();
                if !retries.is_empty() {
                    if let Err(err) = delivery_store.schedule_retry_batch(&retries).await {
                        warn!(error = %err, "Bulk retry failed; leaving chunk pending");
                        continue; 
                    }
                }

                let messages = done
                    .iter()
                    .map(|c| (c.result_stream.as_str(), Message::new(c.outcome.clone())))
                    .collect();
                if let Err(err) = queue.publish_batch(messages).await {
                    warn!(error = %err, "Bulk publish failed; leaving chunk pending");
                    continue;
                }

                ack_ids.extend(done.into_iter().map(|c| c.delivery_id));
            }


            if tasks_failed > 0 {
                warn!(
                    failed_tasks = tasks_failed,
                    acked_count = ack_ids.len(),
                    "Some delivery messages will remain pending"
                );
            }

            if !ack_ids.is_empty() {
                let ack_refs: Vec<&str> = ack_ids.iter().map(String::as_str).collect();

                queue
                    .ack_batch(
                        &assignment.stream,
                        stream_kind::groups::DELIVERY_WORKER,
                        ack_refs.as_slice(),
                    )
                    .await
                    .map_err(|err| anyhow::anyhow!("delivery batch ACK failed: {err}"))?;

                Span::current().record("acked", true);
                debug!(acked_count = ack_refs.len(), "Delivery batch ACKed");
            } else {
                Span::current().record("acked", false);
            }

            Ok(true)
        }
        .instrument(batch_span)
        .await
    }

    fn on_idle(&mut self, idle_passes: u32) -> Option<Self::Report> {
        Some(DeliveryReport::Idle {
            worker_id: self.id,
            idle_passes,
        })
    }
}

const DELIVERY_WORKER_CHANNEL_CAP: usize = 250;
const DELIVERY_REPORT_CHANNEL_CAP: usize = 250;

struct WorkerSlot {
    handle: DeliveryWorkerHandle,
    assignments: HashSet<DeliveryAssignment>,
}

pub struct DeliveryWorkerMaster {
    report_rx: mpsc::Receiver<DeliveryReport>,
    report_tx: mpsc::Sender<DeliveryReport>,
    workers: HashMap<Uuid, WorkerSlot>,
    assignment_to_worker: HashMap<DeliveryAssignment, HashSet<Uuid>>,
    deps: DeliveryWorkerDeps,
}

/// Pure placement decision. `live` contains (worker_id, current_load) for live
/// workers only. Returns a worker to use, or `None` if a new one should spawn.
fn choose_worker(live: &[(Uuid, usize)], max_assignments: usize) -> Option<Uuid> {
    if max_assignments == 0 {
        return None;
    }
    live.iter()
        .filter(|(_, load)| *load < max_assignments)
        .min_by_key(|(_, load)| *load)
        .map(|(id, _)| *id)
}

impl DeliveryWorkerMaster {
    pub fn new(deps: DeliveryWorkerDeps) -> Self {
        let (report_tx, report_rx) = mpsc::channel(DELIVERY_REPORT_CHANNEL_CAP);

        Self {
            report_tx,
            report_rx,
            workers: HashMap::new(),
            assignment_to_worker: HashMap::new(),
            deps,
        }
    }
    pub fn worker_len(&self) -> usize {
        self.workers.len()
    }

    pub fn workers_for_assignment(&self, assignment: &DeliveryAssignment) -> usize {
        self.assignment_to_worker
            .get(assignment)
            .map_or(0, HashSet::len)
    }
    fn drain_reports(&mut self) {
        while let Ok(report) = self.report_rx.try_recv() {
            match report {
                DeliveryReport::Idle {
                    worker_id,
                    idle_passes,
                } => {
                    debug!(
                        worker_id = %worker_id,
                        idle_passes,
                        "Delivery worker idle"
                    );
                }
            }
        }
    }

    fn spawn_worker(&mut self, shutdown_token: &CancellationToken) -> Uuid {
        let id = Uuid::now_v7();
        let handle = DeliveryWorkerHandle::spawn(
            id,
            &self.deps,
            self.report_tx.clone(),
            DELIVERY_WORKER_CHANNEL_CAP,
            shutdown_token.child_token(),
        );

        debug!(worker_id = %id, "Spawned delivery worker");

        self.workers.insert(
            id,
            WorkerSlot {
                handle,
                assignments: HashSet::new(),
            },
        );

        id
    }

    /// Runs one reconciliation pass. Level-triggered and idempotent: work that
    /// cannot be completed in this pass is retried during the next pass.
    pub async fn reconcile(
        &mut self,
        active: &HashSet<DeliveryAssignment>,
        shutdown_token: &CancellationToken,
    ) {
        self.drain_reports();
        self.reap_finished().await;
        self.remove_inactive(active);
        self.ensure_assignments(active, shutdown_token);
        let live = self
            .workers
            .values()
            .filter(|slot| !slot.handle.is_finished())
            .count();

        gauge!(
            METRIC_ACTIVE_WORKERS,
            mimir::lables::WORKER_TYPE => "delivery"
        )
        .set(live as f64);
    }

    /// Cancels every worker and waits for each one, bounded by `timeout`.
    pub async fn shutdown(&mut self, timeout: Duration) {
        self.shutdown_until(Instant::now() + timeout).await;
    }
    pub async fn shutdown_until(&mut self, deadline: Instant) {
        let slots: Vec<_> = self.workers.drain().map(|(_, slot)| slot).collect();
        self.assignment_to_worker.clear();
        for slot in &slots {
            slot.handle.token.cancel();
        }
        for slot in slots {
            slot.handle.shutdown_until(deadline).await;
        }
        gauge!(METRIC_ACTIVE_WORKERS, mimir::lables::WORKER_TYPE => "delivery").set(0.0);
    }

    async fn reap_finished(&mut self) {
        let finished: Vec<Uuid> = self
            .workers
            .iter()
            .filter(|(_, slot)| slot.handle.is_finished())
            .map(|(id, _)| *id)
            .collect();

        for worker_id in finished {
            if let Some(slot) = self.workers.remove(&worker_id) {
                for assignment in &slot.assignments {
                    let should_remove =
                        if let Some(worker_ids) = self.assignment_to_worker.get_mut(assignment) {
                            worker_ids.remove(&worker_id);
                            worker_ids.is_empty()
                        } else {
                            false
                        };

                    if should_remove {
                        self.assignment_to_worker.remove(assignment);
                    }
                }

                debug!(
                    worker_id = %worker_id,
                    "Retiring finished delivery worker"
                );

                slot.handle.reap().await;
            }
        }
    }

    /// Sends Remove for assignments that are no longer active. Internal
    /// bookkeeping changes only after the command is successfully queued.
    fn remove_inactive(&mut self, active: &HashSet<DeliveryAssignment>) {
        let stale: Vec<DeliveryAssignment> = self
            .assignment_to_worker
            .keys()
            .filter(|assignment| !active.contains(*assignment))
            .cloned()
            .collect();

        for assignment in stale {
            let worker_ids = self
                .assignment_to_worker
                .get(&assignment)
                .cloned()
                .unwrap_or_default();
            for worker_id in worker_ids {
                let Some(slot) = self.workers.get_mut(&worker_id) else {
                    continue;
                };
                match slot
                    .handle
                    .cmd_tx
                    .try_send(WorkerCommand::Remove(assignment.clone()))
                {
                    Ok(()) => {
                        slot.assignments.remove(&assignment);
                        if slot.assignments.len() == 0 {
                            slot.handle.token.cancel();
                        }
                        self.remove_worker_mapping(&assignment, &worker_id);
                    }
                    Err(TrySendError::Full(_)) => {
                        debug!(
                            worker_id = %worker_id,
                            stream = %&assignment.stream,
                            "Delivery worker channel full; deferring removal"
                        );
                    }
                    Err(TrySendError::Closed(_)) => {
                        // The next reconciliation pass reaps the finished worker.
                        debug!(
                            worker_id = %worker_id,
                            "Delivery worker channel closed during removal"
                        );
                    }
                }
            }
        }
    }
    fn remove_worker_mapping(&mut self, assignment: &DeliveryAssignment, worker_id: &Uuid) {
        if let Some(worker_ids) = self.assignment_to_worker.get_mut(assignment) {
            worker_ids.remove(worker_id);
            if worker_ids.is_empty() {
                self.assignment_to_worker.remove(assignment);
            }
        }
    }

    fn ensure_assignments(
        &mut self,
        active: &HashSet<DeliveryAssignment>,
        shutdown_token: &CancellationToken,
    ) {
        match &self.deps.config.assignment_worker_mapping {
            AssignmentWorkerMapping::AssignmentsPerWorker(max_assignments) => {
                self.ensure_assignments_per_worker(active, shutdown_token, *max_assignments);
            }
            AssignmentWorkerMapping::WorkersPerAssignment(workers_per_assignment) => {
                self.ensure_workers_per_assignment(active, shutdown_token, *workers_per_assignment);
            }
        }
    }

    fn ensure_assignments_per_worker(
        &mut self,
        active: &HashSet<DeliveryAssignment>,
        shutdown_token: &CancellationToken,
        max_assignments: usize,
    ) {
        if max_assignments == 0 {
            warn!("AssignmentsPerWorker(0) is invalid; no delivery assignments will be placed");
            return;
        }
        for assignment in active {
            if shutdown_token.is_cancelled() {
                break;
            }
            if self
                .assignment_to_worker
                .get(assignment)
                .is_some_and(|workers| !workers.is_empty())
            {
                continue;
            }
            let live: Vec<(Uuid, usize)> = self
                .workers
                .iter()
                .filter(|(_, slot)| !slot.handle.is_finished())
                .map(|(id, slot)| (*id, slot.assignments.len()))
                .collect();
            let worker_id = choose_worker(&live, max_assignments)
                .unwrap_or_else(|| self.spawn_worker(shutdown_token));
            self.send_add(assignment, worker_id);
        }
    }
    fn ensure_workers_per_assignment(
        &mut self,
        active: &HashSet<DeliveryAssignment>,
        shutdown_token: &CancellationToken,
        workers_per_assignment: usize,
    ) {
        if workers_per_assignment == 0 {
            warn!("WorkersPerAssigement(0) is invalid; no delivery assignments will be placed");
            return;
        }
        for assignment in active {
            if shutdown_token.is_cancelled() {
                break;
            }
            let current = self
                .assignment_to_worker
                .get(assignment)
                .map_or(0, HashSet::len);
            let missing = workers_per_assignment.saturating_sub(current);
            for _ in 0..missing {
                if shutdown_token.is_cancelled() {
                    break;
                }
                let worker_id = self.spawn_worker(shutdown_token);
                self.send_add(assignment, worker_id);
            }
        }
    }
    fn send_add(&mut self, assignment: &DeliveryAssignment, worker_id: Uuid) {
        let Some(slot) = self.workers.get_mut(&worker_id) else {
            return;
        };

        match slot
            .handle
            .cmd_tx
            .try_send(WorkerCommand::Add(assignment.clone()))
        {
            Ok(()) => {
                slot.assignments.insert(assignment.clone());
                self.assignment_to_worker
                    .entry(assignment.clone())
                    .or_default()
                    .insert(worker_id);
            }
            Err(TrySendError::Full(_)) => {
                debug!(
                    worker_id = %worker_id,
                   stream = %&assignment.stream,
                    "Delivery worker channel full; assignment deferred to next pass"
                );
            }
            Err(TrySendError::Closed(_)) => {
                warn!(
                    worker_id = %worker_id,
                   stream = %&assignment.stream,
                    "Failed to send delivery assignment; worker channel closed"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worker_with_load(load: usize) -> (Uuid, usize) {
        (Uuid::now_v7(), load)
    }

    #[test]
    fn spawns_when_no_workers_are_live() {
        assert_eq!(choose_worker(&[], 1), None);
    }

    #[test]
    fn picks_the_least_loaded_worker_under_the_soft_cap() {
        let a = worker_with_load(3);
        let b = worker_with_load(1);

        assert_eq!(choose_worker(&[a, b], 4), Some(b.0));
    }

    #[test]
    fn spawns_when_all_workers_are_full_and_below_maximum() {
        let live = vec![worker_with_load(3); 3];

        assert_eq!(choose_worker(&live, 3), None);
    }
}
