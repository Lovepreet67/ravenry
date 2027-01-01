use std::borrow::Cow;

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

use crate::application::{publish::error::PublishError, retry::error::RetryError};
use iam_contracts::auth::error::AuthError;

pub enum HttpError {
    Auth(AuthError),
    Publish(PublishError),
    Retry(RetryError),
}

impl From<AuthError> for HttpError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl From<PublishError> for HttpError {
    fn from(err: PublishError) -> Self {
        Self::Publish(err)
    }
}

impl IntoResponse for HttpError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),

            Self::Publish(err) => {
                let (status, message): (StatusCode, Cow<'static, str>) = match err {
                    PublishError::TopicNotFound => {
                        (StatusCode::NOT_FOUND, Cow::Borrowed("topic not found"))
                    }
                    PublishError::Forbidden => (
                        StatusCode::FORBIDDEN,
                        Cow::Borrowed("publishing is not permitted"),
                    ),
                    PublishError::InvalidRequest(_) => (
                        StatusCode::BAD_REQUEST,
                        Cow::Borrowed("invalid publish request"),
                    ),
                    PublishError::ProjectionUnavailable | PublishError::QueueUnavailable => (
                        StatusCode::SERVICE_UNAVAILABLE,
                        Cow::Borrowed("publishing service temporarily unavailable"),
                    ),
                    PublishError::TopologyError(err) => {
                        (StatusCode::SERVICE_UNAVAILABLE, Cow::Owned(err.clone()))
                    }
                    PublishError::Duplicate => (
                        StatusCode::CONFLICT,
                        Cow::Owned("Request already exist".into()),
                    ),
                    PublishError::Internal(err) => {
                        (StatusCode::INTERNAL_SERVER_ERROR, Cow::Owned(err))
                    }
                };

                (status, Json(json!({ "error": message }))).into_response()
            }
            Self::Retry(err) => {
                let (status, message): (StatusCode, Cow<'static, str>) = match err {
                    RetryError::Forbidden => (
                        StatusCode::FORBIDDEN,
                        Cow::Borrowed("publishing is not permitted"),
                    ),
                    RetryError::InvalidRequest(_) => (
                        StatusCode::BAD_REQUEST,
                        Cow::Borrowed("invalid publish request"),
                    ),
                    RetryError::DeliveryNotFound => {
                        (StatusCode::BAD_REQUEST, Cow::Borrowed("Delivery not found"))
                    }
                    RetryError::QueueUnavailable => (
                        StatusCode::SERVICE_UNAVAILABLE,
                        Cow::Borrowed("publishing service temporarily unavailable"),
                    ),
                    RetryError::TopologyError(err) => {
                        (StatusCode::SERVICE_UNAVAILABLE, Cow::Owned(err.clone()))
                    }
                    RetryError::Duplicate => (
                        StatusCode::CONFLICT,
                        Cow::Owned("Request already exist".into()),
                    ),
                    RetryError::Internal(err) => {
                        (StatusCode::INTERNAL_SERVER_ERROR, Cow::Owned(err))
                    }
                };

                (status, Json(json!({ "error": message }))).into_response()
            }
        }
    }
}
