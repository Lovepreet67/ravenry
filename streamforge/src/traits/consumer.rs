use std::fmt::Debug;

use async_trait::async_trait;

use crate::{error::Result, message::Delivery};

#[async_trait]
pub trait Consumer: Send + Sync + Debug {
    async fn consume(
        &self,
        destination: &str,
        group: &str,
        consumer: &str,
        count: usize,
        wait_ms: usize,
    ) -> Result<Vec<Delivery>>;

    async fn ack(&self, destination: &str, group: &str, delivery_id: &str) -> Result<()>;
    async fn ack_batch(&self, destination: &str, group: &str, delivery_ids: &[&str]) -> Result<()>;

    /// Take over entries idle for at least `min_idle_ms`. Returns the next cursor.
    async fn reclaim(
        &self,
        destination: &str,
        group: &str,
        consumer: &str,
        min_idle_ms: usize,
        cursor: &str,
        count: usize,
    ) -> Result<(String, Vec<Delivery>)>;
}
