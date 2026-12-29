use iam_contracts::topology::error::TopologyError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PublishError {
    #[error("topic not found")]
    TopicNotFound,

    #[error("publishing is not permitted")]
    Forbidden,

    #[error("invalid publish request: {0}")]
    InvalidRequest(String),

    #[error("topic projection is unavailable")]
    ProjectionUnavailable,

    #[error("message queue is unavailable")]
    QueueUnavailable,
    #[error("Topology Error {0}")]
    TopologyError(String),

    #[error("Retry request already exist")]
    Duplicate,

    #[error("{0}")]
    Internal(String),
}

impl From<TopologyError> for PublishError {
    fn from(value: TopologyError) -> Self {
        let err = value.to_string();
        Self::TopologyError(err)
    }
}

impl From<anyhow::Error> for PublishError {
    fn from(value: anyhow::Error) -> Self {
        Self::Internal(value.to_string())
    }
}
