use iam_contracts::keys;
use redis::{aio::ConnectionManager, AsyncCommands};
use uuid::Uuid;

#[derive(Clone)]
pub struct ProjectionStore {
    idempotency_key_ttl: u64,
    connection: ConnectionManager,
}

impl ProjectionStore {
    pub async fn connect(redis_url: &str) -> anyhow::Result<Self> {
        let client = redis::Client::open(redis_url)?;
        let connection = ConnectionManager::new(client).await?;

        Ok(Self {
            connection,
            idempotency_key_ttl: 300,
        })
    }
    pub fn set_idempotency_key_ttl(mut self, val: u64) -> Self {
        self.idempotency_key_ttl = val;
        self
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
        let mut connection = self.connection.clone();

        let topic_id: Option<String> = connection
            .hget(keys::tenant_topics(tenant_id), topic_path)
            .await?;

        topic_id
            .map(|id| {
                Uuid::parse_str(&id)
                    .map_err(|err| anyhow::anyhow!("invalid topic UUID in Redis projection: {err}"))
            })
            .transpose()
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
