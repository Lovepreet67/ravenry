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
}

impl From<TopologyError> for RetryError {
    fn from(value: TopologyError) -> Self {
        let err = value.to_string();
        Self::TopologyError(err)
    }
}
