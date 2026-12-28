use std::sync::Arc;

use async_trait::async_trait;
use iam_contracts::assignments::TopicAssignment;

use crate::core::StreamSource;
use crate::error::Result;

/// Discovers active tenant/topic streams from the registry. The ingester
/// calls this every reconcile interval, so new topics are picked up and
/// removed ones are dropped without a restart.
pub struct RegistrySource {
    assignments: Arc<TopicAssignment>,
}

impl RegistrySource {
    pub fn new(assignments: Arc<TopicAssignment>) -> Self {
        Self { assignments }
    }
}

#[async_trait]
impl StreamSource for RegistrySource {
    async fn streams(&self) -> Result<Vec<String>> {
        let active: Vec<String> = self
            .assignments
            .get_assignments()
            .await
            .expect("To be updated");
        Ok(active)
    }
}
