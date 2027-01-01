use std::collections::HashSet;

use serde::Deserialize;
use uuid::Uuid;

use crate::{
    assignments::error::AssignmentError,
    topology::{error::TopologyError, model::TopologyType},
};

#[derive(Debug, Deserialize, Clone, PartialEq, Eq, Hash)]
pub struct TenantResource {
    pub tenant_id: Uuid,
    pub resource_id: Uuid,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssignmentStrategy {
    /// All resources belonging to these tenants.
    Tenants { tenant_ids: Vec<Uuid> },

    /// Explicitly assigned resources.
    Resources { resources: Vec<TenantResource> },

    /// Explicitly assigned physical partitions.
    Partitions { partitions: Vec<usize> },

    /// All available resources.
    #[default]
    All,
}

impl AssignmentStrategy {
    pub fn validate(&self, topology: &TopologyType) -> Result<(), AssignmentError> {
        match (topology, self) {
            // Static topology:
            // All resources share one physical queue.
            (TopologyType::Static { .. }, Self::All) => Ok(()),

            (TopologyType::Static { .. }, Self::Tenants { .. }) => {
                Err(AssignmentError::TenantAssignmentRequiresDynamicTopology)
            }

            (TopologyType::Static { .. }, Self::Resources { .. }) => {
                Err(AssignmentError::ResourceAssignmentRequiresDynamicTopology)
            }

            (TopologyType::Static { .. }, Self::Partitions { .. }) => {
                Err(AssignmentError::PartitionAssignmentRequiresPartitionedTopology)
            }

            // Partitioned topology:
            // Workers own physical partitions, not individual logical resources.
            (TopologyType::Partitioned(cfg), Self::All) => {
                if cfg.partition_count == 0 {
                    return Err(AssignmentError::Topology(TopologyError::ZeroPartitionCount));
                }

                Ok(())
            }

            (TopologyType::Partitioned(cfg), Self::Partitions { partitions }) => {
                if cfg.partition_count == 0 {
                    return Err(AssignmentError::Topology(TopologyError::ZeroPartitionCount));
                }

                if partitions.is_empty() {
                    return Err(AssignmentError::EmptyAssignment);
                }

                let mut seen = HashSet::new();

                for &partition in partitions {
                    if partition >= cfg.partition_count {
                        return Err(AssignmentError::InvalidPartition {
                            partition,
                            count: cfg.partition_count,
                        });
                    }

                    if !seen.insert(partition) {
                        return Err(AssignmentError::DuplicatePartition(partition));
                    }
                }

                Ok(())
            }

            (TopologyType::Partitioned(_), Self::Tenants { .. }) => {
                Err(AssignmentError::TenantAssignmentRequiresDynamicTopology)
            }

            (TopologyType::Partitioned(_), Self::Resources { .. }) => {
                Err(AssignmentError::ResourceAssignmentRequiresDynamicTopology)
            }

            // Dynamic topology:
            // Each tenant/resource has its own physical queue.
            (TopologyType::Dynamic, Self::All) => Ok(()),

            (TopologyType::Dynamic, Self::Tenants { tenant_ids }) => {
                if tenant_ids.is_empty() {
                    return Err(AssignmentError::EmptyAssignment);
                }

                let mut seen = HashSet::new();

                for tenant_id in tenant_ids {
                    if !seen.insert(tenant_id) {
                        return Err(AssignmentError::DuplicateTenant(*tenant_id));
                    }
                }

                Ok(())
            }

            (TopologyType::Dynamic, Self::Resources { resources }) => {
                if resources.is_empty() {
                    return Err(AssignmentError::EmptyAssignment);
                }

                let mut seen = HashSet::new();

                for resource in resources {
                    if !seen.insert(resource) {
                        return Err(AssignmentError::DuplicateResource {
                            tenant_id: resource.tenant_id,
                            resource_id: resource.resource_id,
                        });
                    }
                }

                Ok(())
            }

            (TopologyType::Dynamic, Self::Partitions { .. }) => {
                Err(AssignmentError::PartitionAssignmentRequiresPartitionedTopology)
            }
        }
    }
}
