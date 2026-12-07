use std::str::FromStr;

use chrono::{DateTime, Utc};
use iam_contracts::destination_delivery::DeliveryRequest;
use serde::de::Error;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryStatus {
    Pending,
    Success,
    Failed,
}

impl DeliveryStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Success => "success",
            Self::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pending" => Some(Self::Pending),
            "success" => Some(Self::Success),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Delivery {
    pub delivery_id: Uuid,
    pub event_id: Uuid,
    pub topic_id: Uuid,
    pub tenant_id: Uuid,
    pub destination_id: Uuid,
    pub error: Option<String>,
    pub status: DeliveryStatus,
    pub current_attempt: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub payload: Option<String>,
    pub destination_config: Option<serde_json::Value>,
}

impl TryInto<DeliveryRequest> for Delivery {
    type Error = serde_json::Error;
    fn try_into(self) -> Result<DeliveryRequest, Self::Error> {
        if self.destination_config.is_none() || self.payload.is_none() {
            return Err(serde_json::Error::custom(
                "destination config or payload is missing",
            ));
        }
        let destination_config = serde_json::from_value(self.destination_config.unwrap())?;
        let payload = serde_json::Value::from_str(&self.payload.unwrap())?;
        Ok(DeliveryRequest {
            schema_version: 1,
            tenant_id: self.tenant_id,
            topic_id: self.topic_id,
            event_id: self.event_id,
            destination_id: self.destination_id,
            delivery_id: self.delivery_id,
            curr_attempt: Some(u64::try_from(self.current_attempt).unwrap_or(1)),
            destination_config: destination_config,
            payload: payload,
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct DeliveryFilter {
    pub event_id: Option<Uuid>,
    pub destination_id: Option<Uuid>,
    pub status: Option<DeliveryStatus>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
}
