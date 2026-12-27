pub mod backup;
pub mod config_store;
pub mod cs2;
pub mod lol;
pub mod rawaccel;
pub mod watcher;

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Backup not found for {0}")]
    BackupNotFound(PathBuf),
    #[error("Config format error: {0}")]
    Format(String),
    #[error("RawAccel writer failed: {0}")]
    RawAccelWriter(String),
}

#[derive(Debug, Clone)]
pub struct FilePatchPreview {
    pub path: PathBuf,
    pub label: String,
    pub old_value: Option<String>,
    pub new_value: String,
    pub detail: String,
}
