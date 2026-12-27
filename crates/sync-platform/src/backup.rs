use crate::PlatformError;
use std::fs;
use std::path::{Path, PathBuf};

pub const BACKUP_SUFFIX: &str = ".sync-everything.bak";

pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(BACKUP_SUFFIX);
    path.with_file_name(name)
}

/// Copies `path` to `<path>.sync-everything.bak` if the backup does not already exist,
/// preserving the user's original unmodified config.
pub fn create_backup_if_missing(path: &Path) -> Result<Option<PathBuf>, PlatformError> {
    if !path.exists() {
        return Ok(None);
    }
    let bak = backup_path(path);
    if bak.exists() {
        return Ok(Some(bak));
    }
    fs::copy(path, &bak).map_err(|source| PlatformError::Io {
        path: bak.clone(),
        source,
    })?;
    Ok(Some(bak))
}

/// Restores `<path>.sync-everything.bak` back over `path`.
pub fn restore_backup(path: &Path) -> Result<PathBuf, PlatformError> {
    let bak = backup_path(path);
    if !bak.exists() {
        return Err(PlatformError::BackupNotFound(path.to_path_buf()));
    }
    fs::copy(&bak, path).map_err(|source| PlatformError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(bak)
}
