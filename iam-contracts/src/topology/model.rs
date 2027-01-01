use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::topology::error::TopologyError;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PartitionTopology {
    pub prefix: String,
    pub partition_count: usize,
}

#[derive(Debug, Clone, PartialEq, Default, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TopologyType {
    Static {
        key: String,
    },
    Partitioned(PartitionTopology),
    #[default]
    Dynamic,
}

impl TopologyType {
    pub fn validate(&self) -> Result<(), TopologyError> {
        match self {
            Self::Static { key } => {
                if key.is_empty() {
                    return Err(TopologyError::EmptyStaticKey);
                }
            }

            Self::Partitioned(cfg) => {
                if cfg.prefix.is_empty() {
                    return Err(TopologyError::EmptyPartitionPrefix);
                }

                if cfg.partition_count == 0 {
                    return Err(TopologyError::ZeroPartitionCount);
                }

                u64::try_from(cfg.partition_count)
                    .map_err(|_| TopologyError::PartitionCountTooLarge)?;
            }

            Self::Dynamic => {}
        }

        Ok(())
    }

    pub fn get_target_key(&self, original_key: &str) -> Result<String, TopologyError> {
        match self {
            Self::Static { key } => Ok(key.clone()),

            Self::Partitioned(cfg) => {
                self.validate()?;

                let count = u64::try_from(cfg.partition_count)
                    .map_err(|_| TopologyError::PartitionCountTooLarge)?;

                let partition = stable_hash(original_key.as_bytes()) % count;

                Ok(format!("{}:{}", cfg.prefix, partition))
            }

            Self::Dynamic => Ok(original_key.to_string()),
        }
    }

    pub fn get_partition_key(&self, partition: usize) -> Result<String, TopologyError> {
        match self {
            Self::Partitioned(cfg) => {
                self.validate()?;

                if partition >= cfg.partition_count {
                    return Err(TopologyError::InvalidPartition {
                        partition,
                        count: cfg.partition_count,
                    });
                }

                Ok(format!("{}:{}", cfg.prefix, partition))
            }

            _ => Err(TopologyError::NotPartitioned),
        }
    }
}

fn stable_hash(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x100000001b3;

    bytes.iter().fold(OFFSET, |hash, byte| {
        (hash ^ (*byte as u64)).wrapping_mul(PRIME)
    })
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SystemTopology {
    #[serde(default)]
    pub stream_topology: TopologyType,
    #[serde(default)]
    pub delivery_topology: TopologyType,
}

impl SystemTopology {
    pub fn validate(&self) -> Result<(), TopologyError> {
        self.stream_topology.validate()?;
        self.delivery_topology.validate()?;

        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemTopologySnapshot {
    pub version: u64,
    pub topology: Arc<SystemTopology>,
}
