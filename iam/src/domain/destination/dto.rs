use std::collections::HashMap;

use chrono::Utc;
use iam_contracts::destination::DestinationType;
use iam_contracts::destination::{
    default_cb_failure_threshold, default_cb_half_open_max_requests, default_cb_open_duration_ms,
    default_max_parallel_requests, deserialize_num_or_string,
};
use serde::{Deserialize, Serialize};

fn default_max_attempts() -> u64 {
    3
}
fn default_retry_delay_ms() -> u64 {
    200
}

#[derive(Deserialize, Debug)]
pub struct CreateDestinationRequest {
    pub name: String,
    pub description: Option<String>,
    pub kind: DestinationType,
    pub destination_url: String,
    pub delivery_timeout_seconds: u64,
    #[serde(default = "default_max_attempts")]
    pub max_attempts: u64,
    #[serde(default = "default_retry_delay_ms")]
    pub retry_delay_ms: u64,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    /// Max in-flight requests to this destination, per worker process
    #[serde(
        default = "default_max_parallel_requests",
        deserialize_with = "deserialize_num_or_string"
    )]
    pub max_parallel_requests: u64,
    /// Consecutive failures before the circuit opens (0 = disabled)
    #[serde(
        default = "default_cb_failure_threshold",
        deserialize_with = "deserialize_num_or_string"
    )]
    pub cb_failure_threshold: u64,
    /// How long the circuit stays open before probing
    #[serde(
        default = "default_cb_open_duration_ms",
        deserialize_with = "deserialize_num_or_string"
    )]
    pub cb_open_duration_ms: u64,
    /// Probe requests allowed while half-open
    #[serde(
        default = "default_cb_half_open_max_requests",
        deserialize_with = "deserialize_num_or_string"
    )]
    pub cb_half_open_max_requests: u64,
}

#[derive(Deserialize, Debug, Serialize)]
pub struct Destination {
    pub id: uuid::Uuid,
    pub name: String,
    pub kind: DestinationType,
    pub destination_url: String,
    pub is_active: bool,
    pub delivery_timeout_seconds: u64,
    pub max_attempts: u64,
    pub retry_delay_ms: u64,
    pub headers: HashMap<String, String>,
    pub max_parallel_requests: u64,
    pub cb_failure_threshold: u64,
    pub cb_open_duration_ms: u64,
    pub cb_half_open_max_requests: u64,
    pub created_by: String,
    pub last_updated_by: String,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

#[derive(Deserialize, Debug)]
pub struct UpdateDestinationRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub kind: Option<DestinationType>,
    pub destination_url: Option<String>,
    pub is_active: Option<bool>,
    pub delivery_timeout_seconds: Option<u64>,
    pub max_attempts: Option<u64>,
    pub retry_delay_ms: Option<u64>,
    pub headers: Option<HashMap<String, String>>,
    pub max_parallel_requests: Option<u64>,
    pub cb_failure_threshold: Option<u64>,
    pub cb_open_duration_ms: Option<u64>,
    pub cb_half_open_max_requests: Option<u64>,
}

#[derive(Deserialize)]
pub struct DestinationFilter {
    pub name: Option<String>,
    pub kind: Option<DestinationType>,
    pub topic_id: Option<uuid::Uuid>,
    pub linked: Option<bool>,
}
