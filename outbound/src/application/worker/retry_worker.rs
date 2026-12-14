use async_trait::async_trait;
use metrics::gauge;
use mimir::names::METRIC_ACTIVE_WORKERS;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};
use tokio::sync::mpsc::{self, error::TrySendError};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::{
    application::worker::runner::{WorkerChannels, WorkerCommand, WorkerRunner, WorkerTask},
    config::worker::{AssignmentWorkerMapping, RetryWorkerConfig},
    platform::redis::DeliveryStore,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RetryAssignment {
    pub destination_delivery_stream: String,
    pub retry_set_key: String,
}

pub enum RetryReport {
    Idle { worker_id: Uuid, idle_passes: u32 },
}

pub struct RetryWorker {
    id: Uuid,
    delivery_store: Arc<DeliveryStore>,
    config: Arc<RetryWorkerConfig>,
}

pub struct RetryWorkerHandle {
    pub id: Uuid,
    cmd_tx: mpsc::Sender<WorkerCommand<RetryAssignment>>,
    token: CancellationToken,
    handle: JoinHandle<()>,
}

impl RetryWorkerHandle {
    pub fn spawn(
        id: Uuid,
        delivery_store: Arc<DeliveryStore>,
        report_tx: mpsc::Sender<RetryReport>,
        channel_cap: usize,
        token: CancellationToken,
        config: Arc<RetryWorkerConfig>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel(channel_cap);
        let idle_sleep = Duration::from_millis(config.idle_interval_millisecs);
        let worker = RetryWorker {
            id,
            delivery_store,
            config,
        };
        let channels = WorkerChannels { cmd_rx, report_tx };
        let task_token = token.clone();
        let handle = tokio::spawn(async move {
            info!(worker_id = %id, "Retry Worker started");
            WorkerRunner::new(worker, channels, idle_sleep, task_token)
                .run()
                .await;
            info!(worker_id = %id, "Retry Worker stopped");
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

    pub async fn reap(self) {
        if let Err(err) = self.handle.await {
            warn!(worker_id = %self.id, error = %err, "Retry worker join failed");
        }
    }

    pub async fn shutdown_until(self, deadline: Instant) {
        self.token.cancel();
        let id = self.id;
        let mut handle = self.handle;

        match tokio::time::timeout_at(deadline, &mut handle).await {
            Ok(Ok(())) => {}
            Ok(Err(err)) => warn!(worker_id = %id, error = %err, "Retry worker join failed"),
            Err(_) => {
                warn!(worker_id = %id, "Retry worker did not stop before deadline; aborting");
                handle.abort();
                let _ = handle.await;
            }
        }
    }

    pub async fn shutdown(self, timeout: Duration) {
        self.shutdown_until(Instant::now() + timeout).await;
    }
}

#[async_trait]
impl WorkerTask for RetryWorker {
    type Assignment = RetryAssignment;
    type Report = RetryReport;

    async fn step(&mut self, assignment: &Self::Assignment) -> Result<bool, anyhow::Error> {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let moved = self
            .delivery_store
            .promote_due_retries(
                &assignment.retry_set_key,
                &assignment.destination_delivery_stream,
                now_ms,
                self.config.batch_size,
            )
            .await?;
        Ok(moved > 0)
    }

    fn on_idle(&mut self, idle_passes: u32) -> Option<Self::Report> {
        Some(RetryReport::Idle {
            worker_id: self.id,
            idle_passes,
        })
    }
}

const RETRY_WORKER_CHANNEL_CAP: usize = 250;
const RETRY_REPORT_CHANNEL_CAP: usize = 250;

struct WorkerSlot {
    handle: RetryWorkerHandle,
    assignments: HashSet<RetryAssignment>,
}

pub struct RetryWorkerMaster {
    report_rx: mpsc::Receiver<RetryReport>,
    report_tx: mpsc::Sender<RetryReport>,
    workers: HashMap<Uuid, WorkerSlot>,
    assignment_to_workers: HashMap<RetryAssignment, HashSet<Uuid>>,
    delivery_store: Arc<DeliveryStore>,
    config: Arc<RetryWorkerConfig>,
}

impl RetryWorkerMaster {
    pub fn new(delivery_store: Arc<DeliveryStore>, config: Arc<RetryWorkerConfig>) -> Self {
        let (report_tx, report_rx) = mpsc::channel(RETRY_REPORT_CHANNEL_CAP);
        Self {
            report_tx,
            report_rx,
            workers: HashMap::new(),
            assignment_to_workers: HashMap::new(),
            delivery_store,
            config,
        }
    }
    pub fn worker_len(&self) -> usize {
        self.workers.len()
    }
    fn drain_reports(&mut self) {
        while let Ok(report) = self.report_rx.try_recv() {
            match report {
                RetryReport::Idle {
                    worker_id,
                    idle_passes,
                } => {
                    debug!(
                        worker_id = %worker_id,
                        idle_passes = idle_passes,
                        "Retry worker idle"
                    );
                }
            }
        }
    }

    fn spawn_worker(&mut self, shutdown_token: &CancellationToken) -> Uuid {
        let id = Uuid::new_v4();
        let handle = RetryWorkerHandle::spawn(
            id,
            self.delivery_store.clone(),
            self.report_tx.clone(),
            RETRY_WORKER_CHANNEL_CAP,
            shutdown_token.child_token(),
            self.config.clone(),
        );
        debug!(worker_id = %id, "Spawned retry worker");
        self.workers.insert(
            id,
            WorkerSlot {
                handle,
                assignments: HashSet::new(),
            },
        );
        id
    }

    pub async fn reconcile(
        &mut self,
        active: &HashSet<RetryAssignment>,
        shutdown_token: &CancellationToken,
    ) {
        self.drain_reports();
        self.reap_finished().await;
        self.remove_inactive(active);

        match &self.config.assignment_worker_mapping {
            AssignmentWorkerMapping::AssignmentsPerWorker(max_assignments) => {
                self.assignments_per_worker(active, shutdown_token, (*max_assignments).max(1));
            }
            AssignmentWorkerMapping::WorkersPerAssignment(workers_per_assignment) => {
                self.workers_per_assignment(
                    active,
                    shutdown_token,
                    (*workers_per_assignment).max(1),
                );
            }
        }

        let live = self
            .workers
            .values()
            .filter(|s| !s.handle.is_finished())
            .count();
        // NOTE: `lables` is misspelled in the mimir crate; rename it there.
        gauge!(METRIC_ACTIVE_WORKERS, mimir::lables::WORKER_TYPE => "retry").set(live as f64);
    }

    pub async fn shutdown(&mut self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let slots: Vec<WorkerSlot> = self.workers.drain().map(|(_, slot)| slot).collect();
        self.assignment_to_workers.clear();

        for slot in &slots {
            slot.handle.token.cancel();
        }
        for slot in slots {
            slot.handle.shutdown_until(deadline).await;
        }
        gauge!(METRIC_ACTIVE_WORKERS, mimir::lables::WORKER_TYPE => "retry").set(0.0);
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
                    self.remove_worker_mapping(assignment, worker_id);
                }
                debug!(worker_id = %worker_id, "Retiring finished retry worker");
                slot.handle.reap().await;
            }
        }
    }

    fn remove_inactive(&mut self, active: &HashSet<RetryAssignment>) {
        let stale: Vec<RetryAssignment> = self
            .assignment_to_workers
            .keys()
            .filter(|a| !active.contains(*a))
            .cloned()
            .collect();

        for assignment in stale {
            let worker_ids: Vec<Uuid> = self
                .assignment_to_workers
                .get(&assignment)
                .map(|ids| ids.iter().copied().collect())
                .unwrap_or_default();

            for worker_id in worker_ids {
                let Some(slot) = self.workers.get_mut(&worker_id) else {
                    self.remove_worker_mapping(&assignment, worker_id);
                    continue;
                };

                match slot
                    .handle
                    .cmd_tx
                    .try_send(WorkerCommand::Remove(assignment.clone()))
                {
                    Ok(()) => {
                        slot.assignments.remove(&assignment);
                        self.remove_worker_mapping(&assignment, worker_id);
                    }
                    Err(TrySendError::Full(_)) => {
                        debug!(
                            worker_id = %worker_id,
                            destination_delivery_stream = %assignment.destination_delivery_stream,
                            retry_set_key = %assignment.retry_set_key,
                            "Retry worker channel full; deferring assignment removal"
                        );
                    }
                    Err(TrySendError::Closed(_)) => {
                        debug!(worker_id = %worker_id, "Retry worker channel closed during removal");
                    }
                }
            }
        }
    }

    fn remove_worker_mapping(&mut self, assignment: &RetryAssignment, worker_id: Uuid) {
        let remove_entry = if let Some(ids) = self.assignment_to_workers.get_mut(assignment) {
            ids.remove(&worker_id);
            ids.is_empty()
        } else {
            false
        };

        if remove_entry {
            self.assignment_to_workers.remove(assignment);
        }
    }

    fn assignments_per_worker(
        &mut self,
        active: &HashSet<RetryAssignment>,
        shutdown_token: &CancellationToken,
        max_assignments: usize,
    ) {
        for assignment in active {
            if shutdown_token.is_cancelled() {
                break;
            }
            if self
                .assignment_to_workers
                .get(assignment)
                .is_some_and(|ids| !ids.is_empty())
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

    fn workers_per_assignment(
        &mut self,
        active: &HashSet<RetryAssignment>,
        shutdown_token: &CancellationToken,
        workers_per_assignment: usize,
    ) {
        for assignment in active {
            if shutdown_token.is_cancelled() {
                break;
            }

            let current = self
                .assignment_to_workers
                .get(assignment)
                .map_or(0, HashSet::len);
            for _ in current..workers_per_assignment {
                if shutdown_token.is_cancelled() {
                    break;
                }
                let worker_id = self.spawn_worker(shutdown_token);
                self.send_add(assignment, worker_id);
            }
        }
    }

    fn send_add(&mut self, assignment: &RetryAssignment, worker_id: Uuid) {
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
                self.assignment_to_workers
                    .entry(assignment.clone())
                    .or_default()
                    .insert(worker_id);
            }
            Err(TrySendError::Full(_)) => {
                debug!(
                    worker_id = %worker_id,
                    destination_delivery_stream = %assignment.destination_delivery_stream,
                    retry_set_key = %assignment.retry_set_key,
                    "Retry worker channel full; assignment deferred to next pass"
                );
            }
            Err(TrySendError::Closed(_)) => {
                warn!(
                    worker_id = %worker_id,
                    destination_delivery_stream = %assignment.destination_delivery_stream,
                    retry_set_key = %assignment.retry_set_key,
                    "Failed to send retry assignment; worker channel closed"
                );
            }
        }
    }
}

fn choose_worker(live: &[(Uuid, usize)], max_assignments: usize) -> Option<Uuid> {
    let &(id, load) = live.iter().min_by_key(|(_, load)| *load)?;
    (load < max_assignments).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(load: usize) -> (Uuid, usize) {
        (Uuid::new_v4(), load)
    }

    #[test]
    fn spawns_when_no_workers() {
        assert_eq!(choose_worker(&[], 10), None);
    }

    #[test]
    fn picks_least_loaded_under_capacity() {
        let a = w(3);
        let b = w(1);
        assert_eq!(choose_worker(&[a, b], 4), Some(b.0));
    }

    #[test]
    fn spawns_when_all_full_and_below_global_max() {
        let live = vec![w(4); 3];
        assert_eq!(choose_worker(&live, 4), None);
    }

    #[test]
    fn returns_none_when_all_workers_are_at_capacity() {
        let live = vec![w(4); 5];
        assert_eq!(choose_worker(&live, 4), None);
    }

    #[test]
    fn capacity_is_configurable() {
        let live = vec![w(2), w(3)];
        assert_eq!(choose_worker(&live, 3), Some(live[0].0));
    }
}
