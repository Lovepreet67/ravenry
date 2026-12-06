use std::collections::HashMap;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::domain::destination::common::DestinationType;
fn default_max_attempts() -> i32 {
    3
}
fn default_retry_delay_ms() -> i32 {
    200
}

#[derive(Deserialize, Debug)]
pub struct CreateDestinationRequest {
    pub name: String,
    pub description: Option<String>,
    pub kind: DestinationType,
    pub destination_url: String,
    pub delivery_timeout_seconds: i32,
    #[serde(default = "default_max_attempts")]
    pub max_attempts: i32,
    #[serde(default = "default_retry_delay_ms")]
    pub retry_delay_ms: i32,
    #[serde(default)]
    pub headers: HashMap<String, String>,
}

#[derive(Deserialize, Debug, Serialize)]
pub struct Destination {
    pub id: uuid::Uuid,
    pub name: String,
    pub kind: DestinationType,
    pub destination_url: String,
    pub is_active: bool,
    pub delivery_timeout_seconds: i32,
    pub max_attempts: i32,
    pub retry_delay_ms: i32,
    pub headers: HashMap<String, String>,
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
    pub delivery_timeout_seconds: Option<i32>,
    pub max_attempts: Option<i32>,
    pub retry_delay_ms: Option<i32>,
    pub headers: Option<HashMap<String, String>>,
}

#[derive(Deserialize)]
pub struct DestinationFilter {
    pub name: Option<String>,
    pub kind: Option<DestinationType>,
    pub topic_id: Option<uuid::Uuid>,
    pub linked: Option<bool>,
}
