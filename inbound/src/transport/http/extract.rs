use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use iam_contracts::auth::{context::AuthContext, error::AuthError};

use crate::state::AppState;

impl FromRequestParts<AppState> for AuthContext {
    type Rejection = AuthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or(AuthError::Unauthorized)?;

        let token = header
            .strip_prefix("Bearer ")
            .filter(|token| !token.is_empty())
            .ok_or(AuthError::Unauthorized)?;

        let auth_context: AuthContext = state.jwt_verifier.verify_token(token)?.into();

        Ok(auth_context)
    }
}

use axum::http::StatusCode;
use uuid::Uuid;

pub struct IdempotencyKey(pub Option<Uuid>);

impl<S> FromRequestParts<S> for IdempotencyKey
where
    S: Send + Sync,
{
    type Rejection = (StatusCode, &'static str);

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        match parts.headers.get("Idempotency-Key") {
            None => Ok(IdempotencyKey(None)),
            Some(val) => {
                let s = val
                    .to_str()
                    .map_err(|_| (StatusCode::BAD_REQUEST, "Invalid Idempotency-Key header"))?;
                let uuid = Uuid::parse_str(s.trim()).map_err(|_| {
                    (
                        StatusCode::BAD_REQUEST,
                        "Idempotency-Key must be a valid UUID",
                    )
                })?;
                Ok(IdempotencyKey(Some(uuid)))
            }
        }
    }
}
