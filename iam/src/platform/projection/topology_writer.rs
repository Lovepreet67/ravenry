use redis::{AsyncCommands, aio::ConnectionManager};
use serde_json::to_string;
use tracing::error;

use iam_contracts::{assignments::topology::SystemTopologySnapshot, keys::SYSTEM_TOPOLOGY};

/// Errors returned while writing the system topology to Redis.
#[derive(Debug)]
pub enum TopologyWriteError {
    Redis(redis::RedisError),
    Serialization(serde_json::Error),
    Validation(String),
}

impl std::fmt::Display for TopologyWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Redis(error) => {
                write!(f, "Redis topology write failed: {error}")
            }
            Self::Serialization(error) => {
                write!(f, "Topology serialization failed: {error}")
            }
            Self::Validation(error) => {
                write!(f, "Topology validation failed: {error}")
            }
        }
    }
}

impl std::error::Error for TopologyWriteError {}

impl From<redis::RedisError> for TopologyWriteError {
    fn from(error: redis::RedisError) -> Self {
        Self::Redis(error)
    }
}

impl From<serde_json::Error> for TopologyWriteError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error)
    }
}

/// Write the system topology configuration to Redis.
///
/// IAM should be the only service calling this function.
pub async fn write_topology(
    connection: &mut ConnectionManager,
    snapshot: &SystemTopologySnapshot,
) -> Result<(), TopologyWriteError> {
    // Validate before publishing the configuration.
    snapshot
        .topology
        .validate()
        .map_err(|error| TopologyWriteError::Validation(error.to_string()))?;

    if snapshot.version == 0 {
        return Err(TopologyWriteError::Validation(
            "Topology version must be greater than zero".to_string(),
        ));
    }

    let payload = to_string(snapshot)?;

    let result: redis::RedisResult<()> = connection.set(SYSTEM_TOPOLOGY, payload).await;

    match result {
        Ok(()) => Ok(()),
        Err(error) => {
            error!(error = %error, "Failed to write system topology to Redis");
            Err(error.into())
        }
    }
}
