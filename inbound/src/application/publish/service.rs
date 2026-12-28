use std::sync::Arc;

use iam_contracts::topology::EventRouter;
use metrics::counter;
use mimir::names;
use streamforge::{message::Message, traits::Queue};
use uuid::Uuid;

use crate::{
    application::publish::{command::PublishCommand, error::PublishError},
    platform::projection_store::ProjectionStore,
};

pub struct PublishService {
    queue: Arc<dyn Queue>,
    projections: ProjectionStore,
    event_router: Arc<EventRouter>,
}

impl PublishService {
    pub fn new(
        queue: Arc<dyn Queue>,
        projections: ProjectionStore,
        event_router: Arc<EventRouter>,
    ) -> Self {
        Self {
            queue,
            projections,
            event_router,
        }
    }

    pub async fn publish(
        &self,
        tenant_id: Uuid,
        command: PublishCommand,
    ) -> Result<String, PublishError> {
        counter!(names::EVENTS_RECEIVED).increment(1);
        command.validate()?;
        let topic_id = self
            .projections
            .resolve_topic_id(tenant_id, &command.topic_path)
            .await
            .map_err(|_| PublishError::ProjectionUnavailable)?
            .ok_or(PublishError::TopicNotFound)?;

        let event = iam_contracts::events::PublishedEvent::new(
            tenant_id,
            topic_id,
            command.destinations,
            command.topic_path,
            command.payload,
        );

        let payload = serde_json::to_vec(&event)
            .map_err(|err| PublishError::InvalidRequest(err.to_string()))?;

        let message = Message::new(payload)
            .with_id(event.event_id.to_string())
            .with_header("tenant_id", tenant_id)
            .with_header("topic_id", topic_id);
        let destination = self.event_router.event_stream_key(tenant_id, topic_id)?;

        let res = self
            .queue
            .publish(&destination, message)
            .await
            .map_err(|_| PublishError::QueueUnavailable)?;
        counter!(names::EVENTS_PUBLISHED).increment(1);
        Ok(res)
    }
}
