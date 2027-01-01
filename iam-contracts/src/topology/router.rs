use std::sync::Arc;

use uuid::Uuid;

use crate::topology::{error::TopologyError, model::SystemTopology};

const PREFIX: &str = "v1";

#[derive(Debug, Clone)]
pub struct EventRouter {
    topology: Arc<SystemTopology>,
}

impl EventRouter {
    pub fn new(topology: Arc<SystemTopology>) -> Self {
        Self { topology }
    }

    /// Base event stream key for a tenant/topic.
    pub fn event_stream_key(
        &self,
        tenant_id: Uuid,
        topic_id: Uuid,
    ) -> Result<String, TopologyError> {
        let logical_key = format!("{}:tenant:{}:topic:{}:events", PREFIX, tenant_id, topic_id,);

        self.topology.stream_topology.get_target_key(&logical_key)
    }

    pub fn event_error_stream_key(
        &self,
        tenant_id: Uuid,
        topic_id: Uuid,
    ) -> Result<String, TopologyError> {
        Ok(format!(
            "{}:error",
            self.event_stream_key(tenant_id, topic_id)?
        ))
    }

    pub fn event_dlq_stream_key(
        &self,
        tenant_id: Uuid,
        topic_id: Uuid,
    ) -> Result<String, TopologyError> {
        Ok(format!(
            "{}:dlq",
            self.event_stream_key(tenant_id, topic_id)?
        ))
    }

    pub fn event_idempotency_base_key(
        &self,
        tenant_id: Uuid,
        topic_id: Uuid,
    ) -> Result<String, TopologyError> {
        Ok(format!(
            "{}:idempotency",
            self.event_stream_key(tenant_id, topic_id)?
        ))
    }
}

#[derive(Debug, Clone)]
pub struct DestinationRouter {
    topology: Arc<SystemTopology>,
}

/// Both keys required by the retry worker's promotion operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryRoute {
    pub retry_set_key: String,
    pub delivery_stream_key: String,
}

impl DestinationRouter {
    pub fn new(topology: Arc<SystemTopology>) -> Self {
        Self { topology }
    }

    /// Base destination key.
    pub fn destination_key(
        &self,
        tenant_id: Uuid,
        destination_id: Uuid,
    ) -> Result<String, TopologyError> {
        let logical_key = format!(
            "{}:tenant:{}:destination:{}",
            PREFIX, tenant_id, destination_id,
        );

        self.topology.delivery_topology.get_target_key(&logical_key)
    }

    pub fn destination_deliveries_stream_key(
        &self,
        tenant_id: Uuid,
        destination_id: Uuid,
    ) -> Result<String, TopologyError> {
        Ok(format!(
            "{}:deliveries",
            self.destination_key(tenant_id, destination_id)?
        ))
    }

    pub fn destination_outcomes_stream_key(
        &self,
        tenant_id: Uuid,
        destination_id: Uuid,
    ) -> Result<String, TopologyError> {
        Ok(format!(
            "{}:outcomes",
            self.destination_key(tenant_id, destination_id)?
        ))
    }

    pub fn destination_dlq_stream_key(
        &self,
        tenant_id: Uuid,
        destination_id: Uuid,
    ) -> Result<String, TopologyError> {
        Ok(format!(
            "{}:dlq",
            self.destination_key(tenant_id, destination_id)?
        ))
    }

    pub fn destination_retry_set_key(
        &self,
        tenant_id: Uuid,
        destination_id: Uuid,
    ) -> Result<String, TopologyError> {
        Ok(format!(
            "{}:retry",
            self.destination_key(tenant_id, destination_id)?
        ))
    }

    /// Resolves both keys used by the retry worker.
    pub fn destination_retry_route(
        &self,
        tenant_id: Uuid,
        destination_id: Uuid,
    ) -> Result<RetryRoute, TopologyError> {
        let base = self.destination_key(tenant_id, destination_id)?;

        Ok(RetryRoute {
            retry_set_key: format!("{}:retry", base),
            delivery_stream_key: format!("{}:deliveries", base),
        })
    }
    pub fn destination_retry_idempotency_base_key(
        &self,
        tenant_id: Uuid,
        destination_id: Uuid,
    ) -> Result<String, TopologyError> {
        Ok(format!(
            "{}:idempotency",
            self.destination_retry_set_key(tenant_id, destination_id)?
        ))
    }
}
