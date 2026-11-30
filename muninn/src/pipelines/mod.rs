use std::sync::Arc;

use iam_contracts::{destination_registory::DestinationRegistory, topic_registory::TopicRegistry};

use crate::core::Pipeline;

pub mod destination_deliveries;
pub mod destination_dlq;
pub mod destination_outcome;
pub mod events;
pub mod events_dlq;
pub mod events_error;

pub fn all(
    registry: Arc<dyn TopicRegistry>,
    destination_registory: Arc<dyn DestinationRegistory>,
) -> Vec<Arc<dyn Pipeline>> {
    return vec![
        Arc::new(events::EventsPipeline::new(registry.clone())),
        Arc::new(events_dlq::EventsDlqPipeline::new(registry.clone())),
        Arc::new(events_error::EventErrorPipeline::new(registry.clone())),
        Arc::new(destination_deliveries::DeliveriesPipeline::new(
            destination_registory.clone(),
        )),
        Arc::new(destination_outcome::DeliveryOutcomePipeline::new(
            destination_registory.clone(),
        )),
        Arc::new(destination_dlq::DeliveryDlqPipeline::new(
            destination_registory.clone(),
        )),
    ];
}
