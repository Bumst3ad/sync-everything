use crate::backup::create_backup_if_missing;
use crate::{FilePatchPreview, PlatformError};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// Discovers League of Legends `PersistedSettings.json` in common Riot Games paths.
pub fn discover_lol_config() -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\Riot Games\League of Legends\Config\PersistedSettings.json"),
        PathBuf::from(r"D:\Riot Games\League of Legends\Config\PersistedSettings.json"),
        PathBuf::from(r"E:\Riot Games\League of Legends\Config\PersistedSettings.json"),
    ];

    candidates.into_iter().find(|p| p.exists())
}

fn find_mouse_speed_mut(root: &mut Value) -> Option<&mut Value> {
    let files = root.get_mut("files")?.as_array_mut()?;
    for file in files {
        let name = file.get("name").and_then(Value::as_str)?;
        if !name.eq_ignore_ascii_case("Game.cfg") {
            continue;
        }
        let sections = file.get_mut("sections")?.as_array_mut()?;
        for section in sections {
            let sname = section.get("name").and_then(Value::as_str)?;
            if !sname.eq_ignore_ascii_case("General") {
                continue;
            }
            let settings = section.get_mut("settings")?.as_array_mut()?;
            for setting in settings {
                let k = setting.get("name").and_then(Value::as_str)?;
                if k.eq_ignore_ascii_case("MouseSpeed") {
                    return setting.get_mut("value");
                }
            }
        }
    }
    None
}

fn parse_i32_value(val: &Value) -> Option<i32> {
    if let Some(i) = val.as_i64() {
        return Some(i as i32);
    }
    if let Some(f) = val.as_f64() {
        return Some(f.round() as i32);
    }
    if let Some(s) = val.as_str() {
        return s.trim().parse::<f64>().ok().map(|f| f.round() as i32);
    }
    None
}

pub fn read_lol_mouse_speed(path: &Path) -> Result<Option<i32>, PlatformError> {
    let text = fs::read_to_string(path).map_err(|source| PlatformError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut root: Value = serde_json::from_str(&text)?;
    Ok(find_mouse_speed_mut(&mut root).and_then(|v| parse_i32_value(v)))
}

pub fn preview_lol_patch(
    path: &Path,
    mouse_speed: i32,
) -> Result<FilePatchPreview, PlatformError> {
    let old = if path.exists() {
        read_lol_mouse_speed(path)?
    } else {
        None
    };
    Ok(FilePatchPreview {
        path: path.to_path_buf(),
        label: "League of Legends (PersistedSettings.json)".to_string(),
        old_value: old.map(|v| v.to_string()),
        new_value: mouse_speed.to_string(),
        detail: format!("Game.cfg -> General -> MouseSpeed = \"{mouse_speed}\""),
    })
}

pub fn apply_lol_patch(path: &Path, mouse_speed: i32) -> Result<(), PlatformError> {
    create_backup_if_missing(path)?;
    let text = fs::read_to_string(path).map_err(|source| PlatformError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut root: Value = serde_json::from_str(&text)?;

    if let Some(val) = find_mouse_speed_mut(&mut root) {
        *val = Value::String(mouse_speed.to_string());
    } else {
        // Attempt to insert MouseSpeed under Game.cfg -> General -> settings.
        let mut inserted = false;
        if let Some(files) = root.get_mut("files").and_then(Value::as_array_mut) {
            for file in files {
                if file
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|n| n.eq_ignore_ascii_case("Game.cfg"))
                    .unwrap_or(false)
                {
                    if let Some(sections) = file.get_mut("sections").and_then(Value::as_array_mut) {
                        for section in sections {
                            if section
                                .get("name")
                                .and_then(Value::as_str)
                                .map(|n| n.eq_ignore_ascii_case("General"))
                                .unwrap_or(false)
                            {
                                if let Some(settings) =
                                    section.get_mut("settings").and_then(Value::as_array_mut)
                                {
                                    settings.push(serde_json::json!({
                                        "name": "MouseSpeed",
                                        "value": mouse_speed.to_string()
                                    }));
                                    inserted = true;
                                }
                            }
                        }
                    }
                }
            }
        }
        if !inserted {
            return Err(PlatformError::Format(
                "Не найдена секция files[Game.cfg].sections[General].settings в PersistedSettings.json".to_string(),
            ));
        }
    }

    let out = serde_json::to_string_pretty(&root)?;
    fs::write(path, out).map_err(|source| PlatformError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{backup_path, restore_backup};

    #[test]
    fn patch_persisted_settings_and_restore() {
        let dir = std::env::temp_dir().join(format!("sync_everything_lol_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("PersistedSettings.json");

        let sample = serde_json::json!({
            "files": [
                {
                    "name": "Game.cfg",
                    "sections": [
                        {
                            "name": "General",
                            "settings": [
                                { "name": "MouseSpeed", "value": "45" },
                                { "name": "Width", "value": "1920" }
                            ]
                        }
                    ]
                }
            ]
        });
        fs::write(&path, serde_json::to_string_pretty(&sample).unwrap()).unwrap();

        assert_eq!(read_lol_mouse_speed(&path).unwrap(), Some(45));
        apply_lol_patch(&path, 50).unwrap();
        assert_eq!(read_lol_mouse_speed(&path).unwrap(), Some(50));
        assert!(backup_path(&path).exists());

        restore_backup(&path).unwrap();
        assert_eq!(read_lol_mouse_speed(&path).unwrap(), Some(45));
        let _ = fs::remove_dir_all(&dir);
    }
}
