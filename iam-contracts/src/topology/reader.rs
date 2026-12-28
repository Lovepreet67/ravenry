use std::sync::Arc;

use redis::{AsyncCommands, aio::ConnectionManager};
use serde_json::from_str;
use tokio::sync::{Mutex, OnceCell};
use tracing::error;

use crate::{
    keys::SYSTEM_TOPOLOGY,
    topology::{error::TopologyError, model::SystemTopologySnapshot},
};

/// Reads and caches the system topology.
///
/// The first successful call reads from Redis.
/// Subsequent calls return the in-memory snapshot.
pub struct TopologyReader {
    connection: Mutex<ConnectionManager>,
    cache: OnceCell<Arc<SystemTopologySnapshot>>,
}

impl TopologyReader {
    pub fn new(connection: ConnectionManager) -> Self {
        Self {
            connection: Mutex::new(connection),
            cache: OnceCell::new(),
        }
    }

    /// Get the system topology.
    ///
    /// Returns the cached snapshot when available.
    /// Otherwise, reads it from Redis, validates it, and caches it.
    pub async fn get_system_topology(&self) -> Result<Arc<SystemTopologySnapshot>, TopologyError> {
        let snapshot = self
            .cache
            .get_or_try_init(|| async {
                let mut connection = self.connection.lock().await;

                let payload: Option<String> = match connection.get(SYSTEM_TOPOLOGY).await {
                    Ok(value) => value,
                    Err(error) => {
                        error!(
                            error = %error,
                            "Failed to read system topology from Redis"
                        );

                        return Err(TopologyError::Redis(error));
                    }
                };

                let payload = payload.ok_or(TopologyError::NotFound)?;

                let snapshot: SystemTopologySnapshot =
                    from_str(&payload).map_err(TopologyError::Serialization)?;

                // Validate the topology before caching it.
                snapshot.topology.validate()?;

                if snapshot.version == 0 {
                    return Err(TopologyError::Validation(
                        "Topology version must be greater than zero".to_string(),
                    ));
                }

                Ok(Arc::new(snapshot))
            })
            .await?;

        Ok(Arc::clone(snapshot))
    }
}
