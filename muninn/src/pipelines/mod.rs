use std::sync::Arc;

use anyhow::Context;
use iam_contracts::{
    assignments::{DestinationAssignment, TopicAssignment},
    destination_registory::DestinationRegistory,
    topic_registory::TopicRegistry,
    topology::{model::SystemTopology, DestinationRouter, EventRouter},
};

use crate::{config::WorkersConfig, core::Pipeline};

pub mod destination_deliveries;
pub mod destination_dlq;
pub mod destination_outcome;
pub mod events;
pub mod events_dlq;
pub mod events_error;

pub struct WorkerAssignment {
    pub destination_delivery_assignement: Option<Arc<DestinationAssignment>>,
    pub destination_dlq_assignement: Option<Arc<DestinationAssignment>>,
    pub destination_outcome_assignement: Option<Arc<DestinationAssignment>>,
    pub events_assignement: Option<Arc<TopicAssignment>>,
    pub events_dlq_assignement: Option<Arc<TopicAssignment>>,
    pub events_error_assignement: Option<Arc<TopicAssignment>>,
}

impl WorkerAssignment {
    pub fn new(
        config: Arc<WorkersConfig>,
        destination_router: DestinationRouter,
        destination_registry: Arc<dyn DestinationRegistory>,
        event_router: EventRouter,
        topic_registry: Arc<dyn TopicRegistry>,
        system_topology: Arc<SystemTopology>,
    ) -> Self {
        let init_dest = |raw: Option<_>, err_msg: &'static str| {
            raw.map(|assignment| {
                Arc::new(
                    DestinationAssignment::new(
                        assignment,
                        system_topology.clone(),
                        destination_registry.clone(),
                        destination_router.clone(),
                    )
                    .context(err_msg)
                    .unwrap(),
                )
            })
        };

        let init_topic = |raw: Option<_>, err_msg: &'static str| {
            raw.map(|assignment| {
                Arc::new(
                    TopicAssignment::new(
                        assignment,
                        system_topology.clone(),
                        topic_registry.clone(),
                        event_router.clone(),
                    )
                    .context(err_msg)
                    .unwrap(),
                )
            })
        };

        Self {
            destination_delivery_assignement: init_dest(
                config.destination_delivery_assignement.clone(),
                "failed to initialize destination delivery assignment",
            ),
            destination_dlq_assignement: init_dest(
                config.destination_dlq_assignement.clone(),
                "failed to initialize destination DLQ assignment",
            ),
            destination_outcome_assignement: init_dest(
                config.destination_outcome_assignement.clone(),
                "failed to initialize destination outcome assignment",
            ),
            events_assignement: init_topic(
                config.events_assignement.clone(),
                "failed to initialize events assignment",
            ),
            events_dlq_assignement: init_topic(
                config.events_dlq_assignement.clone(),
                "failed to initialize events DLQ assignment",
            ),
            events_error_assignement: init_topic(
                config.events_error_assignement.clone(),
                "failed to initialize events error assignment",
            ),
        }
    }
}

pub fn all(worker_assignment: WorkerAssignment) -> Vec<Arc<dyn Pipeline>> {
    let mut active_pipelines: Vec<Arc<dyn Pipeline>> = Vec::new();

    if let Some(event_assignment) = worker_assignment.events_assignement {
        active_pipelines.push(Arc::new(events::EventsPipeline::new(event_assignment)));
    }
    if let Some(events_dlq_assignment) = worker_assignment.events_dlq_assignement {
        active_pipelines.push(Arc::new(events_dlq::EventsDlqPipeline::new(
            events_dlq_assignment,
        )));
    }
    if let Some(events_error_assignment) = worker_assignment.events_error_assignement {
        active_pipelines.push(Arc::new(events_error::EventErrorPipeline::new(
            events_error_assignment,
        )));
    }

    if let Some(destination_delivery_assignement) =
        worker_assignment.destination_delivery_assignement
    {
        active_pipelines.push(Arc::new(destination_deliveries::DeliveriesPipeline::new(
            destination_delivery_assignement,
        )));
    }

    if let Some(destination_outcome_assignement) = worker_assignment.destination_outcome_assignement
    {
        active_pipelines.push(Arc::new(destination_outcome::DeliveryOutcomePipeline::new(
            destination_outcome_assignement,
        )));
    }

    if let Some(destination_dlq_assignement) = worker_assignment.destination_dlq_assignement {
        active_pipelines.push(Arc::new(destination_dlq::DeliveryDlqPipeline::new(
            destination_dlq_assignement,
        )));
    }

    active_pipelines
}
