pub mod delivery_store;
use std::time::Duration;

use anyhow::Result;
pub use delivery_store::DeliveryStore;
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use streamforge::QueueError;

pub async fn connect(redis_url: &str) -> Result<ConnectionManager> {
    let client =
        redis::Client::open(redis_url).map_err(|e| QueueError::Connection(e.to_string()))?;
    let cfg = ConnectionManagerConfig::new()
        .set_connection_timeout(Some(Duration::from_secs(5)))
        .set_response_timeout(Some(Duration::from_secs(10)));
    let connection = ConnectionManager::new_with_config(client, cfg)
        .await
        .map_err(|e| QueueError::Connection(e.to_string()))?;
    Ok(connection)
}
