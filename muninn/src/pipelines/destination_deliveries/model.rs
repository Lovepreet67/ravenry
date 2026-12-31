use iam_contracts::destination_delivery::DeliveryRequest;
use serde_json::Value;

pub const SOURCE: &str = "delivery_requests";
pub const MESSAGE_TYPE: &str = "delivery_request";
pub const SUPPORTED_VERSIONS: &[u16] = &[1];

/// Structural and version checks shared by `prepare` and the projector.
pub fn validate(o: &DeliveryRequest) -> Result<(), String> {
    if !SUPPORTED_VERSIONS.contains(&o.schema_version) {
        return Err(format!("unsupported schema_version {}", o.schema_version));
    }
    Ok(())
}

/// Decodes raw queue bytes. Returns the typed outcome plus the untouched
/// JSON envelope for the inbox. `Err` is a quarantine reason.
pub fn decode(raw: &[u8]) -> Result<(DeliveryRequest, Value), String> {
    let value: Value = serde_json::from_slice(raw).map_err(|e| format!("invalid JSON: {e}"))?;
    let req: DeliveryRequest = serde_json::from_value(value.clone())
        .map_err(|e| format!("invalid delivery request: {e}"))?;
    validate(&req)?;
    Ok((req, value))
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Arc};

    use super::*;
    use chrono::Utc;
    use iam_contracts::destination::{Destination, DestinationType};
    use uuid::Uuid;

    fn sample(_success: bool, _will_retry: bool) -> DeliveryRequest {
        DeliveryRequest {
            schema_version: 1,
            delivery_id: Uuid::new_v4(),
            event_id: Uuid::new_v4(),
            tenant_id: Uuid::new_v4(),
            topic_id: Uuid::new_v4(),
            destination_id: Uuid::new_v4(),
            payload: "working".into(),
            destination_config: Arc::new(Destination {
                id: Uuid::new_v4(),
                name: "test".into(),
                description: None,
                tenant_id: Uuid::new_v4(),
                url: "http://sample.com".into(),
                kind: DestinationType::Http,
                is_active: true,
                timeout: 100,
                max_attempts: 10,
                retry_delay_ms: 2000,
                headers: HashMap::new(),
                created_at: Utc::now(),
                updated_at: Utc::now(),
                max_parallel_requests: 10,
                cb_failure_threshold: 10,
                cb_open_duration_ms: 30_000,
                cb_half_open_max_requests: 1,
                created_by: "asdf".into(),
                last_updated_by: "asdf".into(),
            }),
            curr_attempt: None,
        }
    }

    #[test]
    fn roundtrip() {
        let o = sample(false, true);
        let raw = serde_json::to_vec(&o).unwrap();
        let (d, _) = decode(&raw).unwrap();
        assert_eq!(d.delivery_id, o.delivery_id);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(decode(b"nope").is_err());

        let mut o = sample(true, false);
        o.curr_attempt = Some(0);
        assert!(decode(&serde_json::to_vec(&o).unwrap()).is_err());

        let mut o = sample(true, false);
        o.schema_version = 99;
        assert!(decode(&serde_json::to_vec(&o).unwrap())
            .unwrap_err()
            .contains("unsupported"));
    }
}
