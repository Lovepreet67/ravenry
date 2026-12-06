use std::{collections::HashMap, time::Duration};

use anyhow::{bail, Context};
use iam_contracts::{destination::Destination, keys};
use redis::{
    aio::{ConnectionManager, ConnectionManagerConfig},
    AsyncCommands,
};
use streamforge::QueueError;
use tracing::error;
use uuid::Uuid;

#[derive(Clone)]
pub struct ProjectionStore {
    connection: ConnectionManager,
}

impl ProjectionStore {
    pub async fn connect(redis_url: &str) -> anyhow::Result<Self> {
        let client =
            redis::Client::open(redis_url).map_err(|e| QueueError::Connection(e.to_string()))?;
        let cfg = ConnectionManagerConfig::new()
            .set_connection_timeout(Some(Duration::from_secs(5)))
            .set_response_timeout(Some(Duration::from_secs(10)));
        let connection = ConnectionManager::new_with_config(client, cfg)
            .await
            .map_err(|e| QueueError::Connection(e.to_string()))?;

        Ok(Self { connection })
    }
    pub async fn health_check(&self) -> anyhow::Result<()> {
        let mut connection = self.connection.clone();
        redis::cmd("PING")
            .query_async::<String>(&mut connection)
            .await?;
        Ok(())
    }
    pub async fn get_destination_details(
        &self,
        tenant_id: Uuid,
        destination_ids: &[Uuid],
    ) -> anyhow::Result<Vec<Destination>> {
        let mut connection = self.connection.clone();
        // Round trip 2: fetch all destination hashes in one pipeline.
        let mut pipeline = redis::pipe();

        for destination_id in destination_ids {
            pipeline
                .cmd("HGETALL")
                .arg(keys::destination(tenant_id, *destination_id));
        }

        let configs: Vec<HashMap<String, String>> = pipeline.query_async(&mut connection).await?;

        let mut destinations = Vec::with_capacity(destination_ids.len());

        for (destination_id, fields) in destination_ids.into_iter().zip(configs) {
            if fields.is_empty() {
                bail!(
                    "destination projection missing \
                 (tenant_id={tenant_id}, destination_id={destination_id})"
                );
            }

            let config: Destination = match serde_json::from_value(serde_json::to_value(fields)?) {
                Ok(v) => Ok(v),
                Err(e) => {
                    error!(e=%e, "Error while deserializing destination");
                    Err(e)
                }
            }
            .with_context(|| {
                format!(
                    "invalid destination projection \
                         (tenant_id={tenant_id}, destination_id={destination_id})"
                )
            })?;

            destinations.push(config);
        }

        Ok(destinations)
    }

    pub async fn resolve_topic_destinations(
        &self,
        tenant_id: Uuid,
        topic_id: Uuid,
    ) -> anyhow::Result<Vec<Destination>> {
        let mut connection = self.connection.clone();

        // Round trip 1: fetch every subscribed destination ID.
        let raw_ids: Vec<String> = connection
            .smembers(keys::topic_subscriptions(tenant_id, topic_id))
            .await?;

        if raw_ids.is_empty() {
            return Ok(Vec::new());
        }

        let destination_ids: Vec<Uuid> = raw_ids
            .into_iter()
            .map(|raw_id| {
                Uuid::parse_str(&raw_id).with_context(|| {
                    format!(
                        "invalid destination UUID in subscription set \
                     (tenant_id={tenant_id}, topic_id={topic_id}, id={raw_id})"
                    )
                })
            })
            .collect::<anyhow::Result<_>>()?;
        self.get_destination_details(tenant_id, &destination_ids)
            .await
    }
}
