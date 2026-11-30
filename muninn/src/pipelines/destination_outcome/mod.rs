mod model;
mod projector;
mod source;

use std::sync::Arc;

use iam_contracts::destination_registory::DestinationRegistory;

use crate::core::inbox::NewInboxMessage;
use crate::core::{Pipeline, Projector, StreamSource};

pub struct DeliveryOutcomePipeline {
    source: Arc<dyn StreamSource>,
    projector: Arc<dyn Projector>,
}

impl DeliveryOutcomePipeline {
    pub fn new(registry: Arc<dyn DestinationRegistory>) -> Self {
        Self {
            source: Arc::new(source::DeliveryOutcomeSource::new(registry)),
            projector: Arc::new(projector::DeliveryOutcomesProjector),
        }
    }
}

impl Pipeline for DeliveryOutcomePipeline {
    fn name(&self) -> &'static str {
        model::SOURCE
    }

    fn consumer_group(&self) -> String {
        "munnin-persistence-group".into()
    }

    fn source(&self) -> Arc<dyn StreamSource> {
        self.source.clone()
    }

    fn projector(&self) -> Arc<dyn Projector> {
        self.projector.clone()
    }

    fn prepare(&self, stream_name: &str, queue_message_id: &str, raw: &[u8]) -> NewInboxMessage {
        match model::decode(raw) {
            Ok((o, envelope)) => NewInboxMessage::valid(
                model::SOURCE,
                stream_name,
                queue_message_id,
                model::MESSAGE_TYPE,
                Some(o.schema_version as i32),
                envelope,
            ),
            Err(reason) => NewInboxMessage::malformed(
                model::SOURCE,
                stream_name,
                queue_message_id,
                raw.to_vec(),
                reason,
            ),
        }
    }
}
