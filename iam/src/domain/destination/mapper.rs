use crate::domain::destination::{dto, model};
use iam_contracts::destination::Destination;

impl model::NewDestination {
    pub fn from_req(
        req: dto::CreateDestinationRequest,
        tenant_id: uuid::Uuid,
        created_by: &str,
    ) -> Self {
        Self {
            name: req.name,
            kind: req.kind,
            description: req.description,
            tenant_id: tenant_id,
            destination_url: req.destination_url,
            delivery_timeout_seconds: req.delivery_timeout_seconds,
            retry_delay_ms: req.retry_delay_ms,
            max_attempts: req.max_attempts,
            headers: req.headers,
            max_parallel_requests: req.max_parallel_requests,
            cb_failure_threshold: req.cb_failure_threshold,
            cb_open_duration_ms: req.cb_open_duration_ms,
            cb_half_open_max_requests: req.cb_half_open_max_requests,
            created_by: created_by.into(),
        }
    }
}

impl From<Destination> for dto::Destination {
    fn from(value: Destination) -> Self {
        Self {
            id: value.id,
            name: value.name,
            kind: value.kind,
            destination_url: value.url,
            is_active: value.is_active,
            delivery_timeout_seconds: value.timeout,
            retry_delay_ms: value.retry_delay_ms,
            max_attempts: value.max_attempts,
            headers: value.headers,
            max_parallel_requests: value.max_parallel_requests,
            cb_failure_threshold: value.cb_failure_threshold,
            cb_open_duration_ms: value.cb_open_duration_ms,
            cb_half_open_max_requests: value.cb_half_open_max_requests,
            created_by: value.created_by,
            last_updated_by: value.last_updated_by,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}
pub fn updated_destination(
    mut existing: Destination,
    update_req: dto::UpdateDestinationRequest,
) -> Destination {
    if let Some(name) = update_req.name {
        existing.name = name;
    }
    if let Some(description) = update_req.description {
        existing.description = Some(description);
    }
    if let Some(destination_url) = update_req.destination_url {
        existing.url = destination_url;
    }
    if let Some(delivery_timeout_seconds) = update_req.delivery_timeout_seconds {
        existing.timeout = delivery_timeout_seconds;
    }
    if let Some(kind) = update_req.kind {
        existing.kind = kind;
    }
    if let Some(is_active) = update_req.is_active {
        existing.is_active = is_active;
    }
    if let Some(retry_delay_ms) = update_req.retry_delay_ms {
        existing.retry_delay_ms = retry_delay_ms;
    }
    if let Some(max_attempts) = update_req.max_attempts {
        existing.max_attempts = max_attempts;
    }
    if let Some(headers) = update_req.headers {
        existing.headers = headers;
    }
    if let Some(max_parallel_requests) = update_req.max_parallel_requests {
        existing.max_parallel_requests = max_parallel_requests;
    }
    if let Some(cb_failure_threshold) = update_req.cb_failure_threshold {
        existing.cb_failure_threshold = cb_failure_threshold;
    }
    if let Some(cb_open_duration_ms) = update_req.cb_open_duration_ms {
        existing.cb_open_duration_ms = cb_open_duration_ms;
    }
    if let Some(cb_half_open_max_requests) = update_req.cb_half_open_max_requests {
        existing.cb_half_open_max_requests = cb_half_open_max_requests;
    }

    existing
}
