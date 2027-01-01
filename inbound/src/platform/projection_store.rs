use std::{collections::HashMap, sync::Arc, time::Instant};

use iam_contracts::keys;
use redis::{aio::ConnectionManager, AsyncCommands};
use tokio::sync::RwLock;
use uuid::Uuid;

#[derive(Clone)]
pub struct ProjectionStore {
    idempotency_key_ttl: u64,
    connection: ConnectionManager,
    cache_ttl: u64,
    cache: Arc<RwLock<HashMap<(Uuid, String), (Instant, Option<Uuid>)>>>,
}

impl ProjectionStore {
    pub async fn new(
        redis_url: &str,
        idempotency_key_ttl: u64,
        cache_ttl: u64,
    ) -> anyhow::Result<Self> {
        let client = redis::Client::open(redis_url)?;
        let connection = ConnectionManager::new(client).await?;

        Ok(Self {
            connection,
            idempotency_key_ttl,
            cache_ttl,
            cache: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    pub async fn health_check(&self) -> anyhow::Result<()> {
        let mut connection = self.connection.clone();
        redis::cmd("PING")
            .query_async::<String>(&mut connection)
            .await?;
        Ok(())
    }

    pub async fn resolve_topic_id(
        &self,
        tenant_id: Uuid,
        topic_path: &str,
    ) -> anyhow::Result<Option<Uuid>> {
        let now = Instant::now();

        // 1. Fast path: check in-memory cache under a read lock
        if self.cache_ttl > 0 {
            let guard = self.cache.read().await;
            if let Some((inserted_at, cached_topic_id)) =
                guard.get(&(tenant_id, topic_path.to_string()))
            {
                if now.saturating_duration_since(*inserted_at).as_secs() < self.cache_ttl {
                    return Ok(*cached_topic_id);
                }
            }
            drop(guard);
        }

        // 2. Cache miss or expired: fetch from Redis
        let mut connection = self.connection.clone();
        let raw_id: Option<String> = connection
            .hget(keys::tenant_topics(tenant_id), topic_path)
            .await?;

        let resolved: Option<Uuid> = raw_id
            .map(|id| {
                Uuid::parse_str(&id)
                    .map_err(|err| anyhow::anyhow!("invalid topic UUID in Redis projection: {err}"))
            })
            .transpose()?;

        // 3. Populate cache under a write lock
        if self.cache_ttl > 0 {
            let mut guard = self.cache.write().await;
            guard.insert(
                (tenant_id, topic_path.to_owned()),
                (Instant::now(), resolved),
            );
        }

        Ok(resolved)
    }

    pub async fn idempotency_check(&self, key: &str) -> anyhow::Result<bool> {
        let mut connection = self.connection.clone();
        let acquired: bool = redis::cmd("SET")
            .arg(&key)
            .arg("")
            .arg("NX")
            .arg("EX")
            .arg(self.idempotency_key_ttl)
            .query_async(&mut connection)
            .await?;
        Ok(acquired)
    }
    pub async fn drop_idempotency_check(&self, key: &str) -> anyhow::Result<bool> {
        let mut connection = self.connection.clone();
        let del_count: u64 = connection.del(key).await?;
        Ok(del_count > 0)
    }
}
