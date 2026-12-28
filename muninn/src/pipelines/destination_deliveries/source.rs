use std::sync::Arc;

use crate::error::Result;
use iam_contracts::assignments::DestinationAssignment;

use crate::core::StreamSource;

pub struct DeliverySource {
    assignments: Arc<DestinationAssignment>,
}
impl DeliverySource {
    pub fn new(assignments: Arc<DestinationAssignment>) -> Self {
        Self { assignments }
    }
}

#[async_trait::async_trait]
impl StreamSource for DeliverySource {
    async fn streams(&self) -> Result<Vec<String>> {
        let active = self
            .assignments
            .get_assignments()
            .await
            .expect("To be updated");
        Ok(active.iter().map(|t| format!("{}:deliveries", t)).collect())
    }
}
