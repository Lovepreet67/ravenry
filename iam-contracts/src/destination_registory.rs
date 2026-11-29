use std::time::Duration;

use crate::{
    keys::ACTIVE_DESTINATION_STREAMS,
    streams::{destination_deliveries, destination_dlq, destination_outcomes},
};
use anyhow::{Context, Result};
use async_trait::async_trait;
use redis::{
    AsyncCommands,
    aio::{ConnectionManager, ConnectionManagerConfig},
};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DestinationStream {
    pub tenant_id: Uuid,
    pub destination_id: Uuid,
}

impl DestinationStream {
    pub fn delivery_destination(&self) -> String {
        destination_deliveries(self.tenant_id, self.destination_id)
    }
    pub fn outcome_destination(&self) -> String {
        destination_outcomes(self.tenant_id, self.destination_id)
    }
    pub fn dlq_destination(&self) -> String {
        destination_dlq(self.tenant_id, self.destination_id)
    }
}

#[async_trait]
pub trait DestinationRegistory: Send + Sync {
    async fn list_active(&self) -> Result<Vec<DestinationStream>>;
}

#[derive(Clone)]
pub struct RedisDestinationRegistry {
    connection: ConnectionManager,
}

impl RedisDestinationRegistry {
    pub async fn connect(redis_url: &str) -> Result<Self> {
        let client =
            redis::Client::open(redis_url).context("Error while creating the redis client")?;
        let cfg = ConnectionManagerConfig::new()
            .set_connection_timeout(Some(Duration::from_secs(5)))
            .set_response_timeout(Some(Duration::from_secs(10)));
        let connection = ConnectionManager::new_with_config(client, cfg)
            .await
            .context("Error while creating the connection")?;

        Ok(Self { connection })
    }
}

#[async_trait]
impl DestinationRegistory for RedisDestinationRegistry {
    async fn list_active(&self) -> Result<Vec<DestinationStream>> {
        let mut connection = self.connection.clone();

        let entries: Vec<String> = connection
            .smembers(ACTIVE_DESTINATION_STREAMS)
            .await
            .context("failed to read active topic registry")?;

        let mut destinations = Vec::with_capacity(entries.len());

        for entry in entries {
            let (tenant_id, destination_id) = entry
                .split_once('_')
                .with_context(|| format!("invalid destination registry entry: {entry}"))?;

            let tenant_id = Uuid::parse_str(tenant_id)
                .with_context(|| format!("invalid tenant UUID in registry entry: {entry}"))?;

            let destination_id = Uuid::parse_str(destination_id)
                .with_context(|| format!("invalid destination UUID in registry entry: {entry}"))?;

            destinations.push(DestinationStream {
                tenant_id,
                destination_id,
            });
        }

        destinations.sort_by_key(|destination| (destination.tenant_id, destination.destination_id));

        Ok(destinations)
    }
}
