mod assignment;
mod destination_assignment;
mod error;
mod topic_assignment;

pub use assignment::{AssignmentStrategy, TenantResource};
pub use destination_assignment::DestinationAssignment;
pub use topic_assignment::TopicAssignment;

pub use error::AssignmentError;
