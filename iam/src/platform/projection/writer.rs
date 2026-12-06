use std::println;

use redis::{Script, aio::ConnectionManager};
use serde_json::to_string;
use tracing::{error, info};
use uuid::Uuid;

use crate::platform::projection::rebuild::TenantProjection;

use iam_contracts::keys::{ACTIVE_TOPIC_STREAMS, tenant_projection_keys};

const REPLACE_PROJECTION_SCRIPT: &str = include_str!("./writer_script.lua");

/// Errors returned while replacing a tenant's Redis projection.
#[derive(Debug)]
pub enum ProjectionWriteError {
    Redis(redis::RedisError),
    Serialization(serde_json::Error),
}

impl std::fmt::Display for ProjectionWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Redis(error) => {
                return write!(f, "Redis projection write failed: {error}");
            }
            Self::Serialization(error) => {
                return write!(f, "Projection serialization failed: {error}");
            }
        }
    }
}

impl std::error::Error for ProjectionWriteError {}

impl From<redis::RedisError> for ProjectionWriteError {
    fn from(error: redis::RedisError) -> Self {
        Self::Redis(error)
    }
}

impl From<serde_json::Error> for ProjectionWriteError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error)
    }
}

/// Atomically replace a tenant's Redis projection.
///
/// Pass `None` when the tenant no longer exists in PostgreSQL.
pub async fn write_projection(
    connection: &mut ConnectionManager,
    tenant_id: Uuid,
    projection: Option<&TenantProjection>,
) -> Result<(), ProjectionWriteError> {
    info!("Writing the projection to redis");
    // Validate that the projection belongs to the requested tenant.
    if let Some(projection) = projection {
        if projection.tenant.id != tenant_id {
            return Err(ProjectionWriteError::Serialization(serde_json::Error::io(
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Projection tenant ID does not match the requested tenant",
                ),
            )));
        }
    }

    let payload = match projection {
        Some(projection) => to_string(projection)?,
        None => String::new(),
    };
    info!(payload);

    let index_key = tenant_projection_keys(tenant_id);

    let script = Script::new(REPLACE_PROJECTION_SCRIPT);

    let _: i32 = match script
        .key(index_key)
        .key(ACTIVE_TOPIC_STREAMS)
        .arg(payload)
        .arg(tenant_id.to_string())
        .invoke_async(connection)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            error!(e=%e,"Error from redis");
            return Err(e.into());
        }
    };

    Ok(())
}
