use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use std::{default, sync::Arc};

use crate::destination::ResolvedDestination;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliveryRequest {
    pub schema_version: u16,
    pub delivery_id: Uuid,
    pub event_id: Uuid,
    pub tenant_id: Uuid,
    pub topic_id: Uuid,
    pub destination_id: Uuid,
    pub payload: serde_json::Value,
    pub destination_config: Arc<ResolvedDestination>,
    pub curr_attempt: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliveryOutcome {
    pub schema_version: u16,
    pub delivery_id: Uuid,
    pub attempt_id: Uuid,
    pub attempt: u32,
    pub event_id: Uuid,
    pub tenant_id: Uuid,
    pub topic_id: Uuid,
    pub destination_id: Uuid,
    pub success: bool,
    pub will_retry: bool,
    pub status_code: Option<u16>,
    pub raw_response: Option<Value>,
    pub error: Option<String>,
    pub attempted_at: DateTime<Utc>,
    pub next_attempt_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliveryDlq {
    pub schema_version: u16,
    pub event_id: Uuid,
    pub raw_payload: Option<String>,
    pub tenant_id: Uuid,
    pub topic_id: Uuid,
    pub destination_id: Uuid,
    pub delivery_id: Uuid,
    pub error: String,
}

impl DeliveryDlq {
    pub fn new(
        event_id: Uuid,
        raw_payload: Option<String>,
        tenant_id: Uuid,
        topic_id: Uuid,
        destination_id: Uuid,
        delivery_id: Uuid,
        error: String,
    ) -> Self {
        Self {
            schema_version: 1,
            event_id,
            raw_payload,
            tenant_id,
            topic_id,
            destination_id,
            delivery_id,
            error,
        }
    }
}
