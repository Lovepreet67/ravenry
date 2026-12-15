use std::{collections::HashSet, sync::Arc};

use anyhow::Context;
use uuid::Uuid;

use crate::{
    assignments::{
        AssignmentError, AssignmentStrategy, DestinationRouter, SystemTopology, TopologyType,
    },
    destination_registory::DestinationRegistory,
};

#[derive(Debug, Clone)]
pub struct DestinationAssignment {
    pub strategy: AssignmentStrategy,
    pub topology: Arc<SystemTopology>,
    pub registry: Arc<dyn DestinationRegistory>,
    pub router: DestinationRouter,
}

impl DestinationAssignment {
    pub fn new(
        strategy: AssignmentStrategy,
        topology: Arc<SystemTopology>,
        registry: Arc<dyn DestinationRegistory>,
        router: DestinationRouter,
    ) -> Result<Self, AssignmentError> {
        topology.validate()?;
        strategy.validate(&topology.delivery_topology)?;

        Ok(Self {
            strategy,
            topology,
            registry,
            router,
        })
    }

    pub async fn get_assignments(&self) -> anyhow::Result<Vec<String>> {
        let mut assignments = Vec::new();

        match (&self.topology.delivery_topology, &self.strategy) {
            // Static topology:
            // All destinations share one physical queue.
            (TopologyType::Static { key }, AssignmentStrategy::All) => {
                assignments.push(key.clone());
            }

            // Partitioned topology:
            // All physical partitions belong to this worker.
            (TopologyType::Partitioned(cfg), AssignmentStrategy::All) => {
                for partition in 0..cfg.partition_count {
                    let key = self
                        .topology
                        .delivery_topology
                        .get_partition_key(partition)?;

                    assignments.push(key);
                }
            }

            // Partitioned topology:
            // Only explicitly assigned partitions.
            (TopologyType::Partitioned(_), AssignmentStrategy::Partitions { partitions }) => {
                for &partition in partitions {
                    let key = self
                        .topology
                        .delivery_topology
                        .get_partition_key(partition)?;

                    assignments.push(key);
                }
            }

            // Dynamic topology:
            // Discover active destinations and assign all of them.
            (TopologyType::Dynamic, AssignmentStrategy::All) => {
                let destinations = self
                    .registry
                    .list_active()
                    .await
                    .context("failed to list active destinations")?;

                for destination in destinations {
                    let key = self
                        .router
                        .destination_key(destination.tenant_id, destination.destination_id)?;

                    assignments.push(key);
                }
            }

            // Dynamic topology:
            // Assign all active destinations belonging to selected tenants.
            (TopologyType::Dynamic, AssignmentStrategy::Tenants { tenant_ids }) => {
                let tenant_ids: HashSet<Uuid> = tenant_ids.iter().copied().collect();

                let destinations = self
                    .registry
                    .list_active()
                    .await
                    .context("failed to list active destinations")?;

                for destination in destinations {
                    if tenant_ids.contains(&destination.tenant_id) {
                        let key = self
                            .router
                            .destination_key(destination.tenant_id, destination.destination_id)?;

                        assignments.push(key);
                    }
                }
            }

            // Dynamic topology:
            // Assign explicitly selected tenant/destination resources.
            (TopologyType::Dynamic, AssignmentStrategy::Resources { resources }) => {
                let destinations = self
                    .registry
                    .list_active()
                    .await
                    .context("failed to list active destinations")?;

                for destination in destinations {
                    let is_assigned = resources.iter().any(|resource| {
                        resource.tenant_id == destination.tenant_id
                            && resource.resource_id == destination.destination_id
                    });

                    if is_assigned {
                        let key = self
                            .router
                            .destination_key(destination.tenant_id, destination.destination_id)?;

                        assignments.push(key);
                    }
                }
            }

            // Invalid combinations should already have been rejected
            // by the constructor.
            (TopologyType::Static { .. }, _) => {
                anyhow::bail!("invalid assignment for static delivery topology");
            }

            (TopologyType::Partitioned(_), _) => {
                anyhow::bail!("invalid assignment for partitioned delivery topology");
            }

            (TopologyType::Dynamic, AssignmentStrategy::Partitions { .. }) => {
                anyhow::bail!(
                    "partition assignment is not supported for dynamic delivery topology"
                );
            }
        }

        // Avoid duplicate physical streams.
        assignments.sort();
        assignments.dedup();

        Ok(assignments)
    }
}
