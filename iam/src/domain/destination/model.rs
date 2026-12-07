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
    pub created_by: String,
}
