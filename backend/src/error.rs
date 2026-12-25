use thiserror::Error;

#[derive(Debug, Error)]
pub enum BackendError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("parse error: {0}")]
    Parse(String),

    #[error("invalid filter value for {field}: {value}")]
    InvalidFilter { field: &'static str, value: String },

    #[error("unsupported database schema version {found}, expected at most {expected}")]
    UnsupportedSchemaVersion { found: u32, expected: u32 },

    #[error("historical snapshot rollback rejected: {0}")]
    SnapshotRollback(String),

    #[cfg(feature = "sync")]
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),

    #[cfg(feature = "sync")]
    #[error("upstream error from {source_name}: {detail}")]
    Upstream {
        source_name: &'static str,
        detail: String,
    },
}

pub type Result<T> = std::result::Result<T, BackendError>;
