use std::sync::Arc;

use iam_contracts::assignments::AssignmentStrategy;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssignmentWorkerMapping {
    AssignmentsPerWorker(usize),
    WorkersPerAssignment(usize),
}

#[derive(Clone, Debug, Deserialize)]
pub struct StreamWorkerConfig {
    pub consumer_group: String,
    pub consumer_name_prefix: String,
    pub assignment: Option<AssignmentStrategy>,
    pub assignment_worker_mapping: AssignmentWorkerMapping,
    pub batch_size: usize,
    pub idle_interval_secs: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DeliveryWorkerConfig {
    pub consumer_group: String,
    pub consumer_name_prefix: String,
    pub assignment: Option<AssignmentStrategy>,
    pub assignment_worker_mapping: AssignmentWorkerMapping,
    pub batch_size: usize,
    pub idle_interval_secs: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RetryWorkerConfig {
    pub batch_size: usize,
    pub assignment: Option<AssignmentStrategy>,
    pub assignment_worker_mapping: AssignmentWorkerMapping,
    pub idle_interval_millisecs: u64,
}

#[derive(Debug, Deserialize)]
pub struct WorkerConfig {
    pub registry_refresh_interval_secs: u64,
    pub shutdown_grace_secs: u64,
    pub stream_worker_config: StreamWorkerConfig,
    pub delivery_worker_config: DeliveryWorkerConfig,
    pub retry_worker_config: RetryWorkerConfig,
}

#[derive(Debug, Clone)]
pub struct WorkerRuntimeConfig {
    pub registry_refresh_interval_secs: u64,
    pub shutdown_grace_secs: u64,
    pub stream_worker_config: Arc<StreamWorkerConfig>,
    pub delivery_worker_config: Arc<DeliveryWorkerConfig>,
    pub retry_worker_config: Arc<RetryWorkerConfig>,
}

impl From<WorkerConfig> for WorkerRuntimeConfig {
    fn from(config: WorkerConfig) -> Self {
        Self {
            shutdown_grace_secs: config.shutdown_grace_secs,
            registry_refresh_interval_secs: config.registry_refresh_interval_secs,
            stream_worker_config: Arc::new(config.stream_worker_config),
            delivery_worker_config: Arc::new(config.delivery_worker_config),
            retry_worker_config: Arc::new(config.retry_worker_config),
        }
    }
}
