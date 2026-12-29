use thiserror::Error;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    /// The lease expired and another worker took the row.
    #[error("inbox message {0} is no longer claimed by this worker")]
    LeaseLost(i64),

    #[error("stream source error: {0}")]
    Source(String),
}

impl From<anyhow::Error> for Error {
    fn from(err: anyhow::Error) -> Self {
        // as only pipeline source will do the emit this error
        Self::Source(format!("{err:#}"))
    }
}
