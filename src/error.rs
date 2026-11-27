use crate::domain::{ExecutionRecord, TrialOutcome};
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("configuration error: {0}")]
    Configuration(String),
    #[error("invalid configuration in {path}: {reason}")]
    Parse { path: PathBuf, reason: String },
    #[error("storage invariant: {0}")]
    Invariant(String),
    #[error("unsupported database schema {found}; supported version is {supported}")]
    Schema { found: u32, supported: u32 },
    #[error("not found: {0}")]
    NotFound(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("invalid stored record: {0}")]
    Json(#[from] serde_json::Error),
    #[error("execution error: {0}")]
    Execution(String),
    #[error(
        "changed content or filenames contain a forwarded secret. Metrixa omitted the patch and rejected grading"
    )]
    SecretPatch,
    #[error("agent discovery failed ({outcome:?}): {diagnostic}")]
    Discovery {
        outcome: TrialOutcome,
        execution: Box<ExecutionRecord>,
        stdout: String,
        stderr: String,
        diagnostic: String,
    },
}

pub type Result<T> = std::result::Result<T, Error>;
