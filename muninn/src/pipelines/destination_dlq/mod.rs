mod model;
mod projector;
mod source;

use std::sync::Arc;

use iam_contracts::destination_registory::DestinationRegistory;

use crate::core::inbox::NewInboxMessage;
use crate::core::{Pipeline, Projector, StreamSource};

pub struct DeliveryDlqPipeline {
    source: Arc<dyn StreamSource>,
    projector: Arc<dyn Projector>,
}

impl DeliveryDlqPipeline {
    pub fn new(registry: Arc<dyn DestinationRegistory>) -> Self {
        Self {
            source: Arc::new(source::DeliveryDlqSource::new(registry)),
            projector: Arc::new(projector::DeliveryDlqProjector),
        }
    }
}

impl Pipeline for DeliveryDlqPipeline {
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
