mod model;
mod projector;
mod source;

use std::sync::Arc;

use iam_contracts::assignments::DestinationAssignment;
use iam_contracts::stream_kind;

use crate::core::inbox::NewInboxMessage;
use crate::core::{Pipeline, Projector, StreamSource};

pub struct DeliveryOutcomePipeline {
    source: Arc<dyn StreamSource>,
    projector: Arc<dyn Projector>,
}

impl DeliveryOutcomePipeline {
    pub fn new(assignments: Arc<DestinationAssignment>) -> Self {
        Self {
            source: Arc::new(source::DeliveryOutcomeSource::new(assignments)),
            projector: Arc::new(projector::DeliveryOutcomesProjector),
        }
    }
}

impl Pipeline for DeliveryOutcomePipeline {
    fn name(&self) -> &'static str {
        model::SOURCE
    }

    fn consumer_group(&self) -> &'static str {
        stream_kind::groups::MUNNIN
    }
    fn stream_kind(&self) -> stream_kind::StreamKind {
        stream_kind::StreamKind::DestinationOutcomes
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
