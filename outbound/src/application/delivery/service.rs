use std::{sync::Arc, time::Duration};

use chrono::Utc;
use iam_contracts::destination_delivery::{DeliveryOutcome, DeliveryRequest};
use serde_json::json;
use tracing::instrument;
use uuid::Uuid;

use crate::application::delivery::{
    destination_gaurd::CircuitBreakers,
    http_publisher::HttpPublisher,
    retry::{RetryDecision, RetryPolicy},
};

#[derive(Clone)]
pub struct DeliveryService {
    publisher: Arc<HttpPublisher>,
    breakers: Arc<CircuitBreakers>,
}

impl DeliveryService {
    pub fn new(publisher: Arc<HttpPublisher>) -> Self {
        Self {
            publisher,
            breakers: Arc::new(CircuitBreakers::default()),
        }
    }

    #[instrument(skip_all,fields(delivery_id=%request.delivery_id))]
    pub async fn execute_delivery(
        &self,
        request: DeliveryRequest,
    ) -> anyhow::Result<DeliveryOutcome> {
        let attempt_id = Uuid::now_v7();
        if let Err(wait) = self.breakers.admit(&*request.destination_config) {
            let attempted_at = Utc::now();
            let mut outcome = DeliveryOutcome {
                schema_version: 1,
                delivery_id: request.delivery_id,
                attempt_id,
                attempt: request.curr_attempt.unwrap_or(1),
                event_id: request.event_id,
                tenant_id: request.tenant_id,
                topic_id: request.topic_id,
                destination_id: request.destination_id,
                success: false,
                will_retry: false,
                raw_response: Some(json!({
                    "destination_error": {"circuit_breaker":"destination is circuit breaked"},
                })),
                status_code: Some(503),
                error: Some("Destination Circuit breaked ".to_string()),
                attempted_at,
                next_attempt_at: None,
            };
            let retry_policy = RetryPolicy::new(
                request.destination_config.max_attempts,
                request.destination_config.retry_delay_ms,
            );

            match retry_policy.on_failure(request.curr_attempt.unwrap_or(1)) {
                RetryDecision::RetryAt(_) => {
                    outcome.will_retry = true;
                    outcome.next_attempt_at = Some(
                        attempted_at
                            + wait
                            + Duration::from_millis(u64::from(
                                attempted_at.timestamp_subsec_micros() % 1000,
                            )),
                    );
                }

                RetryDecision::GiveUp => {
                    outcome.will_retry = false;
                }
            }
            return Ok(outcome);
        }

        let mut outcome = self
            .publisher
            .deliver(&request, attempt_id, request.curr_attempt.unwrap_or(1))
            .await;
        self.breakers.record(
            &request.destination_config,
            outcome.status_code.unwrap_or(500) < 420,
        );
        if outcome.success {
            return Ok(outcome);
        }
        let retry_policy = RetryPolicy::new(
            request.destination_config.max_attempts,
            request.destination_config.retry_delay_ms,
        );

        match retry_policy.on_failure(request.curr_attempt.unwrap_or(1)) {
            RetryDecision::RetryAt(next_attempt_at) => {
                outcome.will_retry = true;
                outcome.next_attempt_at = Some(next_attempt_at);
            }

            RetryDecision::GiveUp => {
                outcome.will_retry = false;
            }
        }
        Ok(outcome)
    }

    // /// Derives a stable delivery ID from the event and destination IDs.
    pub fn delivery_id(event_id: Uuid, destination_id: Uuid) -> Uuid {
        let name = format!("{event_id}:{destination_id}");

        Uuid::new_v5(&Uuid::NAMESPACE_OID, name.as_bytes())
    }
}
