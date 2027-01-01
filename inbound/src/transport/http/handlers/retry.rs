use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};
use iam_contracts::auth::context::AuthContext;
use reqwest::header;
use serde_json::{json, Value};

use crate::{
    application::retry::command::RetryCommand,
    state::AppState,
    transport::http::{error::HttpError, extract::IdempotencyKey},
};

pub async fn retry(
    State(state): State<AppState>,
    headers: HeaderMap,
    auth_context: AuthContext,
    IdempotencyKey(idempotency_key): IdempotencyKey,
    Path(tenant_id): Path<uuid::Uuid>,
    Json(command): Json<RetryCommand>,
) -> Result<Json<Value>, HttpError> {
    // Tenant context must come from a trusted, validated identity.
    // Replace this with the actual tenant context from your IAM contract.
    auth_context.assert_tenant_any_access(tenant_id, &state.config.iam.publish_roles)?;
    // we need to get the header from the request headers
    let auth_token = headers
        .get(header::AUTHORIZATION)
        .and_then(|val| val.to_str().ok())
        .unwrap_or("unknown");
    let message_id = state
        .retry_service
        .initiate_retry(auth_token, tenant_id, idempotency_key, command)
        .await
        .map_err(HttpError::Retry)?;

    Ok(Json(json!({
        "status": "Queued",
        "message_id": message_id
    })))
}
