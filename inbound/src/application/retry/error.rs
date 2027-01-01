use iam_contracts::topology::error::TopologyError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RetryError {
    #[error("delivery not found")]
    DeliveryNotFound,

    #[error("invalid publish request: {0}")]
    InvalidRequest(String),

    #[error("publishing is not permitted")]
    Forbidden,

    #[error("message queue is unavailable")]
    QueueUnavailable,
    #[error("Topology Error {0}")]
    TopologyError(String),
    #[error("Retry request already exist")]
    Duplicate,

    #[error("{0}")]
    Internal(String),
}

impl From<TopologyError> for RetryError {
    fn from(value: TopologyError) -> Self {
        let err = value.to_string();
        Self::TopologyError(err)
    }
}

impl From<anyhow::Error> for RetryError {
    fn from(value: anyhow::Error) -> Self {
        Self::Internal(value.to_string())
    }
}
