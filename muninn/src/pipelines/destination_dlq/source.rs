use std::sync::Arc;

use crate::error::{Error, Result};
use iam_contracts::destination_registory::DestinationRegistory;

use crate::core::StreamSource;

pub struct DeliveryDlqSource {
    registry: Arc<dyn DestinationRegistory>,
}
impl DeliveryDlqSource {
    pub fn new(registry: Arc<dyn DestinationRegistory>) -> Self {
        Self { registry }
    }
}

#[async_trait::async_trait]
impl StreamSource for DeliveryDlqSource {
    async fn streams(&self) -> Result<Vec<String>> {
        let active = self
            .registry
            .list_active()
            .await
            .map_err(|e| Error::Source(e.to_string()))?;
        Ok(active.iter().map(|d| d.dlq_destination()).collect())
    }
}
