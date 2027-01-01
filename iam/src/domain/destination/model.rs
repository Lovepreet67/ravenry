use std::collections::HashMap;

use iam_contracts::destination::DestinationType;

pub struct NewDestination {
    pub name: String,
    pub kind: DestinationType,
    pub description: Option<String>,
    pub destination_url: String,
    pub delivery_timeout_seconds: u64,
    pub max_attempts: u64,
    pub retry_delay_ms: u64,
    pub tenant_id: uuid::Uuid,
    pub headers: HashMap<String, String>,
    pub max_parallel_requests: u64,
    pub cb_failure_threshold: u64,
    pub cb_open_duration_ms: u64,
    pub cb_half_open_max_requests: u64,
    pub created_by: String,
}
