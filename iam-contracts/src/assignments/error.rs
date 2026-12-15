use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum TopologyError {
    #[error("partition count cannot be zero")]
    ZeroPartitionCount,

    #[error("partition count is too large")]
    PartitionCountTooLarge,

    #[error("static topology key cannot be empty")]
    EmptyStaticKey,

    #[error("partition topology prefix cannot be empty")]
    EmptyPartitionPrefix,

    #[error("partition {partition} is out of range (partition count: {count})")]
    InvalidPartition { partition: usize, count: usize },

    #[error("operation requires partitioned topology")]
    NotPartitioned,
}

#[derive(Debug, Error)]
pub enum AssignmentError {
    #[error("tenant assignment requires dynamic topology")]
    TenantAssignmentRequiresDynamicTopology,

    #[error("resource assignment requires dynamic topology")]
    ResourceAssignmentRequiresDynamicTopology,

    #[error("partition assignment requires partitioned topology")]
    PartitionAssignmentRequiresPartitionedTopology,

    #[error("partition {partition} is out of range (partition count: {count})")]
    InvalidPartition { partition: usize, count: usize },

    #[error("assignment cannot be empty")]
    EmptyAssignment,

    #[error("duplicate partition {0} in assignment")]
    DuplicatePartition(usize),

    #[error("duplicate tenant {0} in assignment")]
    DuplicateTenant(Uuid),

    #[error("duplicate resource assignment for tenant {tenant_id}, resource {resource_id}")]
    DuplicateResource { tenant_id: Uuid, resource_id: Uuid },

    #[error(transparent)]
    Topology(#[from] TopologyError),
}
