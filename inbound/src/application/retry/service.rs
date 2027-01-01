use std::sync::Arc;

use iam_contracts::topology::DestinationRouter;
use metrics::counter;
use mimir::names;
use streamforge::{message::Message, traits::Queue};
use uuid::Uuid;

use crate::{
    application::retry::{command::RetryCommand, error::RetryError},
    platform::{huginn::HugginService, projection_store::ProjectionStore},
};

pub struct RetryService {
    queue: Arc<dyn Queue>,
    huginn: Arc<HugginService>,
    projections: Arc<ProjectionStore>,
    destination_router: Arc<DestinationRouter>,
}

impl RetryService {
    pub fn new(
        queue: Arc<dyn Queue>,
        huginn: Arc<HugginService>,
        projections: Arc<ProjectionStore>,
        destination_router: Arc<DestinationRouter>,
    ) -> Self {
        Self {
            queue,
            huginn,
            projections,
            destination_router,
        }
    }

    pub async fn initiate_retry(
        &self,
        auth_token: &str,
        tenant_id: Uuid,
        idempotency_key: Option<Uuid>,
        command: RetryCommand,
    ) -> Result<String, RetryError> {
        counter!(names::MANUAL_RETRY_RECEIVED).increment(1);
        // get the value from the huggin service
        let delivery_request = self
            .huginn
            .get_delivery_by_id(auth_token, &tenant_id, &command.delivery_id)
            .await
            .map_err(|err| RetryError::InvalidRequest(err.to_string()))?;
        let mut delivery_request = delivery_request.ok_or(RetryError::DeliveryNotFound)?;

        if let Some(curr_attempt) = delivery_request.curr_attempt {
            delivery_request.curr_attempt = Some(curr_attempt + 1);
        } else {
            delivery_request.curr_attempt = Some(1);
        }
        let payload = serde_json::to_vec(&delivery_request)
            .map_err(|err| RetryError::InvalidRequest(err.to_string()))?;

        let message = Message::new(payload).with_id(delivery_request.delivery_id.to_string());
        let stream_destination = self
            .destination_router
            .destination_deliveries_stream_key(tenant_id, delivery_request.destination_id)?;
        // if idempotency key is present we will use it
        let mut redis_idempotency_key = None;
        if let Some(idempotency_key) = idempotency_key {
            let idempotency_key_base = self
                .destination_router
                .destination_retry_idempotency_base_key(tenant_id, command.destination_id)?;
            redis_idempotency_key = Some(format!("{}:{}", idempotency_key_base, idempotency_key));
        }
        if let Some(redis_idempotency_key) = &redis_idempotency_key {
            if !self
                .projections
                .idempotency_check(&redis_idempotency_key)
                .await?
            {
                return Err(RetryError::Duplicate);
            }
        }

        let message_id = match self
            .queue
            .publish(&stream_destination, message)
            .await
            .map_err(|_| RetryError::QueueUnavailable)
        {
            Ok(id) => id,
            Err(err) => {
                // we will try to drop the idempotency key
                if let Some(redis_idempotency_key) = &redis_idempotency_key {
                    let _ = self
                        .projections
                        .drop_idempotency_check(&redis_idempotency_key)
                        .await;
                }
                return Err(err);
            }
        };
        counter!(names::MANUAL_RETRY_PUBLISHED).increment(1);
        Ok(message_id)
    }
}
