use iam_contracts::destination_delivery::DeliveryDlq;
use serde_json::Value;

pub const SOURCE: &str = "delivery-dlq";
pub const MESSAGE_TYPE: &str = "delivery_dlq";
pub const SUPPORTED_VERSIONS: &[u16] = &[1];

/// Structural and version checks shared by `prepare` and the projector.
pub fn validate(o: &DeliveryDlq) -> Result<(), String> {
    if !SUPPORTED_VERSIONS.contains(&o.schema_version) {
        return Err(format!("unsupported schema_version {}", o.schema_version));
    }
    Ok(())
}

/// Decodes raw queue bytes. Returns the typed outcome plus the untouched
/// JSON envelope for the inbox. `Err` is a quarantine reason.
pub fn decode(raw: &[u8]) -> Result<(DeliveryDlq, Value), String> {
    let value: Value = serde_json::from_slice(raw).map_err(|e| format!("invalid JSON: {e}"))?;
    let res: DeliveryDlq = serde_json::from_value(value.clone())
        .map_err(|e| format!("invalid delivery outcome: {e}"))?;
    validate(&res)?;
    Ok((res, value))
}
