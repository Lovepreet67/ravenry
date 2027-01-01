use std::fmt::Debug;

use crate::error::Result;
use async_trait::async_trait;
use iam_contracts::stream_kind::StreamKind;

#[async_trait]
pub trait QueueAdmin: Send + Sync + Debug {
    async fn ensure_group(&self, destination: &str, kind: StreamKind) -> Result<()>;
}
