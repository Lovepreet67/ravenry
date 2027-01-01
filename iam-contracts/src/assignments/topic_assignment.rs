use std::{collections::HashSet, sync::Arc};

use anyhow::Context;
use uuid::Uuid;

use crate::{
    assignments::{AssignmentError, AssignmentStrategy},
    topic_registory::TopicRegistry,
    topology::{
        model::{SystemTopology, TopologyType},
        router::EventRouter,
    },
};

#[derive(Debug, Clone)]
pub struct TopicAssignment {
    pub strategy: AssignmentStrategy,
    pub topology: Arc<SystemTopology>,
    pub registry: Arc<dyn TopicRegistry>,
    pub router: EventRouter,
}

impl TopicAssignment {
    pub fn new(
        strategy: AssignmentStrategy,
        topology: Arc<SystemTopology>,
        registry: Arc<dyn TopicRegistry>,
        router: EventRouter,
    ) -> Result<Self, AssignmentError> {
        topology.validate()?;
        strategy.validate(&topology.stream_topology)?;

        Ok(Self {
            strategy,
            topology,
            registry,
            router,
        })
    }

    pub async fn get_assignments(&self) -> anyhow::Result<Vec<String>> {
        let mut assignments = Vec::new();

        match (&self.topology.stream_topology, &self.strategy) {
            // Static topology:
            // All resources share one physical queue.
            (TopologyType::Static { key }, AssignmentStrategy::All) => {
                assignments.push(key.clone());
            }

            // Partitioned topology:
            // All physical partitions belong to this worker.
            (TopologyType::Partitioned(cfg), AssignmentStrategy::All) => {
                for partition in 0..cfg.partition_count {
                    let key = self.topology.stream_topology.get_partition_key(partition)?;
                    assignments.push(key);
                }
            }

            // Partitioned topology:
            // Only explicitly assigned partitions.
            (TopologyType::Partitioned(_cfg), AssignmentStrategy::Partitions { partitions }) => {
                for &partition in partitions {
                    let key = self.topology.stream_topology.get_partition_key(partition)?;
                    assignments.push(key);
                }
            }

            // Dynamic topology:
            // Discover active topics and assign all of them.
            (TopologyType::Dynamic, AssignmentStrategy::All) => {
                let topics = self
                    .registry
                    .list_active()
                    .await
                    .context("failed to list active topics")?;
                for topic in topics {
                    let key = self
                        .router
                        .event_stream_key(topic.tenant_id, topic.topic_id)?;
                    assignments.push(key);
                }
            }

            // Dynamic topology:
            // Assign all active topics belonging to selected tenants.
            (TopologyType::Dynamic, AssignmentStrategy::Tenants { tenant_ids }) => {
                let tenant_ids: HashSet<Uuid> = tenant_ids.iter().copied().collect();

                let topics = self
                    .registry
                    .list_active()
                    .await
                    .context("failed to list active topics")?;

                for topic in topics {
                    if tenant_ids.contains(&topic.tenant_id) {
                        let key = self
                            .router
                            .event_stream_key(topic.tenant_id, topic.topic_id)?;
                        assignments.push(key);
                    }
                }
            }

            // Dynamic topology:
            // Assign explicitly selected topics.
            (TopologyType::Dynamic, AssignmentStrategy::Resources { resources }) => {
                let topics = self
                    .registry
                    .list_active()
                    .await
                    .context("failed to list active topics")?;

                for topic in topics {
                    let is_assigned = resources.iter().any(|resource| {
                        resource.tenant_id == topic.tenant_id
                            && resource.resource_id == topic.topic_id
                    });

                    if is_assigned {
                        let key = self
                            .router
                            .event_stream_key(topic.tenant_id, topic.topic_id)?;

                        assignments.push(key);
                    }
                }
            }

            // Invalid combinations should already have been rejected
            // by the constructor.
            (TopologyType::Static { .. }, _) => {
                return Err(anyhow::anyhow!(
                    "invalid assignment for static topic topology"
                ));
            }

            (TopologyType::Partitioned(_), _) => {
                return Err(anyhow::anyhow!(
                    "invalid assignment for partitioned topic topology"
                ));
            }

            (TopologyType::Dynamic, AssignmentStrategy::Partitions { .. }) => {
                return Err(anyhow::anyhow!(
                    "partition assignment is not supported for dynamic topology"
                ));
            }
        }

        // Avoid duplicate physical streams.
        assignments.sort();
        assignments.dedup();

        Ok(assignments)
    }
}
