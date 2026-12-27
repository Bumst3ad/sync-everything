use crate::PlatformError;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use sync_core::{AspectMode, MatchMethod, MonitorSpec, SyncMode};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub dpi: f64,
    pub cs2_sens: f64,
    pub monitor: MonitorSpec,
    pub aspect: AspectMode,
    pub match_method: MatchMethod,
    pub sync_mode: SyncMode,
    pub cs2_config_path: String,
    pub lol_config_path: String,
    pub rawaccel_dir: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dpi: 800.0,
            cs2_sens: 1.3,
            monitor: MonitorSpec::fhd_1080p(),
            aspect: AspectMode::Native16x9,
            match_method: MatchMethod::MdvPercent(0.0),
            sync_mode: SyncMode::GlobalRawAccel,
            cs2_config_path: String::new(),
            lol_config_path: String::new(),
            rawaccel_dir: String::new(),
        }
    }
}

pub fn app_config_dir() -> PathBuf {
    ProjectDirs::from("com", "sync-everything", "sync-everything")
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".sync-everything"))
}

pub fn app_config_path() -> PathBuf {
    app_config_dir().join("config.json")
}

pub fn profiles_dir() -> PathBuf {
    app_config_dir().join("profiles")
}

pub fn load_settings() -> AppSettings {
    let path = app_config_path();
    let Ok(text) = fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_settings(settings: &AppSettings) -> Result<(), PlatformError> {
    let dir = app_config_dir();
    fs::create_dir_all(&dir).map_err(|source| PlatformError::Io {
        path: dir.clone(),
        source,
    })?;
    let path = app_config_path();
    let json = serde_json::to_string_pretty(settings)?;
    fs::write(&path, json).map_err(|source| PlatformError::Io { path, source })?;
    Ok(())
}
