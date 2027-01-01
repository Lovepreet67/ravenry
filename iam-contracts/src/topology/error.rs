use thiserror::Error;

#[derive(Debug, Error)]
pub enum TopologyError {
    #[error("partition count cannot be zero")]
    ZeroPartitionCount,

    #[error("partition count is too large")]
    PartitionCountTooLarge,

    #[error("static topology key cannot be empty")]
    EmptyStaticKey,

    #[error("partition topology prefix cannot be empty")]
    EmptyPartitionPrefix,

    #[error("partition {partition} is out of range (partition count: {count})")]
    InvalidPartition { partition: usize, count: usize },

    #[error("operation requires partitioned topology")]
    NotPartitioned,

    #[error("Redis topology read failed: {0}")]
    Redis(redis::RedisError),
    #[error("Topology deserialization failed: {0}")]
    Serialization(serde_json::Error),
    #[error("Topology validation failed: {0}")]
    Validation(String),
    #[error("System topology configuration was not found in Redis")]
    NotFound,
}

impl From<redis::RedisError> for TopologyError {
    fn from(error: redis::RedisError) -> Self {
        Self::Redis(error)
    }
}

impl From<serde_json::Error> for TopologyError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error)
    }
}
