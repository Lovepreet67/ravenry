use async_trait::async_trait;
use iam_contracts::stream_kind::StreamKind;
use redis::{AsyncCommands, aio::ConnectionManager, streams::StreamInfoConsumersReply};

use crate::{
    error::{QueueError, Result},
    traits::admin::QueueAdmin,
};

use super::RedisStream;

#[async_trait]
impl QueueAdmin for RedisStream {
    async fn ensure_group(&self, destination: &str, kind: StreamKind) -> Result<()> {
        let mut conn: ConnectionManager = self.conn.clone();
        for g in kind.groups() {
            let result: std::result::Result<String, redis::RedisError> = redis::cmd("XGROUP")
                .arg("CREATE")
                .arg(destination)
                .arg(g)
                .arg("0")
                .arg("MKSTREAM")
                .query_async(&mut conn)
                .await;
            match result {
                Err(error) if error.code() == Some("BUSYGROUP") => {}
                Err(error) => return Err(QueueError::Setup(error.to_string())),
                _ => {}
            }
        }
        Ok(())
    }
    async fn remove_dead_consumers(
        &self,
        destination: &str,
        group: &str,
        idle_ms: usize,
    ) -> Result<usize> {
        let mut conn = self.conn.clone();
        let info: StreamInfoConsumersReply = conn
            .xinfo_consumers(destination, group)
            .await
            .map_err(|e| QueueError::Consume(e.to_string()))?;

        let mut removed = 0;
        for c in info
            .consumers
            .iter()
            .filter(|c| c.pending == 0 && c.idle >= idle_ms)
        {
            let _: i64 = conn
                .xgroup_delconsumer(destination, group, &c.name)
                .await
                .map_err(|e| QueueError::Consume(e.to_string()))?;
            removed += 1;
        }
        Ok(removed)
    }
}
