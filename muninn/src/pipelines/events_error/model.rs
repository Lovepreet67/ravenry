use iam_contracts::events::EventError;
use serde_json::Value;

use crate::core::{inbox::InboxMessage, ProjectError};

pub const SOURCE: &str = "events-error";
pub const MESSAGE_TYPE: &str = "event_error";
const MAX_ERROR_CHARS: usize = 2000;

/// Decodes raw queue bytes. Returns the typed outcome plus the untouched
/// JSON envelope for the inbox. `Err` is a quarantine reason.
pub fn decode(raw: &[u8]) -> Result<(EventError, Value), String> {
    let value: Value = serde_json::from_slice(raw).map_err(|e| format!("invalid JSON: {e}"))?;
    let req: EventError = serde_json::from_value(value.clone())
        .map_err(|e| format!("invalid event error message: {e}"))?;
    Ok((req, value))
}

pub fn decode_and_validate(msg: &InboxMessage) -> Result<EventError, ProjectError> {
    let payload = msg
        .payload
        .as_ref()
        .ok_or_else(|| ProjectError::Invalid("inbox row has no payload".into()))?;

    let mut ev: EventError = serde_json::from_value(payload.clone())?;

    // The column is newline-delimited, one error per line. Keep each
    // error on a single line, and bounded in size.
    let cleaned: String = ev
        .error
        .replace(['\n', '\r'], " ")
        .trim()
        .chars()
        .take(MAX_ERROR_CHARS)
        .collect();
    if cleaned.is_empty() {
        return Err(ProjectError::Invalid(format!(
            "event {} error message is empty",
            ev.event_id
        )));
    }
    ev.error = cleaned;
    Ok(ev)
}
