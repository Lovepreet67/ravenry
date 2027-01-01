use async_trait::async_trait;
use iam_contracts::stream_kind::StreamKind;
use redis::aio::ConnectionManager;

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
}
