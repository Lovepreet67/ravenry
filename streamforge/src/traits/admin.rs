use std::fmt::Debug;

use crate::error::Result;
use async_trait::async_trait;
use iam_contracts::stream_kind::StreamKind;

#[async_trait]
pub trait QueueAdmin: Send + Sync + Debug {
    async fn ensure_group(&self, destination: &str, kind: StreamKind) -> Result<()>;
    /// Delete consumers with nothing pending that have been idle too long.
    async fn remove_dead_consumers(
        &self,
        destination: &str,
        group: &str,
        idle_ms: usize,
    ) -> Result<usize>;
}
