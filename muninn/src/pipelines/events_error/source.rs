use std::sync::Arc;

use crate::error::Result;
use iam_contracts::assignments::TopicAssignment;

use crate::core::StreamSource;

pub struct EventErrorSource {
    assignments: Arc<TopicAssignment>,
}
impl EventErrorSource {
    pub fn new(assignments: Arc<TopicAssignment>) -> Self {
        Self { assignments }
    }
}

#[async_trait::async_trait]
impl StreamSource for EventErrorSource {
    async fn streams(&self) -> Result<Vec<String>> {
        let active = self
            .assignments
            .get_assignments()
            .await
            .expect("To be updated");
        Ok(active.iter().map(|t| format!("{}:error", t)).collect())
    }
}
