use crate::backup::create_backup_if_missing;
use crate::PlatformError;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct RawAccelPaths {
    pub dir: PathBuf,
    pub writer_exe: PathBuf,
    pub settings_json: PathBuf,
}

/// Discovers an existing RawAccel installation in common Windows folders.
pub fn discover_rawaccel() -> Option<RawAccelPaths> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    {
        candidates.push(PathBuf::from(r"C:\RawAccel"));
        candidates.push(PathBuf::from(r"C:\Program Files\RawAccel"));
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join("RawAccel"));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let p = PathBuf::from(profile);
            candidates.push(p.join("Desktop").join("RawAccel"));
            candidates.push(p.join("Downloads").join("RawAccel"));
        }
    }
    let _ = &mut candidates;

    for dir in candidates {
        let writer_exe = dir.join("writer.exe");
        let settings_json = dir.join("settings.json");
        if writer_exe.exists() {
            return Some(RawAccelPaths {
                dir,
                writer_exe,
                settings_json,
            });
        }
    }
    None
}

fn round6(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

fn patch_profile_object(obj: &mut serde_json::Map<String, Value>, mult: f64, yx_ratio: f64, profile_name: &str) {
    let mult_val = json!(round6(mult));
    let yx_val = json!(round6(yx_ratio));

    // Support RawAccel v1.6+ schema ("Sens multiplier", "Y/X output DPI ratio")
    // as well as camelCase legacy forks ("sensMultiplier", "yxOutputDPIRatio").
    if obj.contains_key("Sens multiplier") {
        obj.insert("Sens multiplier".to_string(), mult_val.clone());
    } else if obj.contains_key("sensMultiplier") {
        obj.insert("sensMultiplier".to_string(), mult_val.clone());
    } else {
        obj.insert("Sens multiplier".to_string(), mult_val.clone());
    }

    if obj.contains_key("Y/X output DPI ratio") {
        obj.insert("Y/X output DPI ratio".to_string(), yx_val.clone());
    } else if obj.contains_key("yxOutputDPIRatio") {
        obj.insert("yxOutputDPIRatio".to_string(), yx_val.clone());
    } else if obj.contains_key("yXOutputDPIRatio") {
        obj.insert("yXOutputDPIRatio".to_string(), yx_val.clone());
    } else {
        obj.insert("Y/X output DPI ratio".to_string(), yx_val.clone());
    }

    if !obj.contains_key("name") {
        obj.insert("name".to_string(), json!(profile_name));
    }
}

/// Generates a clean RawAccel v1.6.1 `settings.json` or patches an existing JSON string
/// in place while keeping unknown user fields intact.
pub fn build_or_patch_settings_json(
    existing_json: Option<&str>,
    sens_multiplier: f64,
    yx_ratio: f64,
    profile_name: &str,
) -> Result<String, PlatformError> {
    if let Some(raw) = existing_json {
        let mut root: Value = serde_json::from_str(raw)?;
        if let Some(profiles) = root.get_mut("profiles").and_then(Value::as_array_mut) {
            if let Some(first) = profiles.first_mut().and_then(Value::as_object_mut) {
                patch_profile_object(first, sens_multiplier, yx_ratio, profile_name);
            } else {
                profiles.push(default_profile_value(sens_multiplier, yx_ratio, profile_name));
            }
        } else if let Some(obj) = root.as_object_mut() {
            patch_profile_object(obj, sens_multiplier, yx_ratio, profile_name);
        }
        return Ok(serde_json::to_string_pretty(&root)?);
    }

    let root = json!({
        "### Accel modes ###": "classic | jump | natural | synchronous | power | lut | noaccel",
        "### Cap modes ###": "in_out | input | output",
        "version": "1.6.1",
        "defaultDeviceConfig": {
            "disable": false,
            "setExtraInfo": false,
            "DPI": 0,
            "Polling rate Hz": 0
        },
        "devices": [],
        "profiles": [
            default_profile_value(sens_multiplier, yx_ratio, profile_name)
        ]
    });

    Ok(serde_json::to_string_pretty(&root)?)
}

fn default_profile_value(sens_multiplier: f64, yx_ratio: f64, profile_name: &str) -> Value {
    json!({
        "name": profile_name,
        "Stretches domain for horizontal vs vertical inputs": {
            "x": 1.0,
            "y": 1.0
        },
        "Stretches accel range for horizontal vs vertical inputs": {
            "x": 1.0,
            "y": 1.0
        },
        "Whole or horizontal accel parameters": {
            "mode": "noaccel",
            "Gain / Velocity": true,
            "inputOffset": 0.0,
            "outputOffset": 0.0,
            "acceleration": 0.005,
            "decayRate": 0.1,
            "gamma": 1.0,
            "motivity": 1.5,
            "exponentClassic": 2.0,
            "scale": 1.0,
            "exponentPower": 0.05,
            "limit": 1.5,
            "syncSpeed": 5.0,
            "smooth": 0.5,
            "Cap / Jump": {
                "x": 15.0,
                "y": 1.5
            },
            "Cap mode": "output",
            "data": []
        },
        "Vertical accel parameters": {
            "mode": "noaccel",
            "Gain / Velocity": true,
            "inputOffset": 0.0,
            "outputOffset": 0.0,
            "acceleration": 0.005,
            "decayRate": 0.1,
            "gamma": 1.0,
            "motivity": 1.5,
            "exponentClassic": 2.0,
            "scale": 1.0,
            "exponentPower": 0.05,
            "limit": 1.5,
            "syncSpeed": 5.0,
            "smooth": 0.5,
            "Cap / Jump": {
                "x": 15.0,
                "y": 1.5
            },
            "Cap mode": "output",
            "data": []
        },
        "Input speed calculation parameters": {
            "Whole/combined accel": true,
            "lpNorm": 2.0,
            "Time in ms after which an input is ignored": 100.0
        },
        "Coalescing parameters": {
            "Output DPI": 1000.0,
            "Y/X output DPI ratio": round6(yx_ratio),
            "L/R output DPI ratio": 1.0,
            "Up/Down output DPI ratio": 1.0,
            "Degrees of rotation": 0.0,
            "Degrees of angle snapping": 0.0,
            "Input speed cap": 0.0
        },
        "Sens multiplier": round6(sens_multiplier),
        "Y/X output DPI ratio": round6(yx_ratio),
        "L/R output DPI ratio": 1.0,
        "Up/Down output DPI ratio": 1.0,
        "Degrees of rotation": 0.0,
        "Degrees of angle snapping": 0.0,
        "Input speed cap": 0.0
    })
}

pub fn write_profile_file(path: &Path, json_content: &str) -> Result<(), PlatformError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|source| PlatformError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
    }
    if path.exists() {
        create_backup_if_missing(path)?;
    }
    fs::write(path, json_content).map_err(|source| PlatformError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(())
}

/// Calls RawAccel `writer.exe <settings_json>` on Windows.
/// On non-Windows hosts returns a clear dry-run status message.
pub fn apply_with_writer(writer_exe: &Path, settings_json: &Path) -> Result<String, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        if !writer_exe.exists() {
            return Err(PlatformError::RawAccelWriter(format!(
                "writer.exe не найден: {}",
                writer_exe.display()
            )));
        }
        let output = std::process::Command::new(writer_exe)
            .arg(settings_json)
            .output()
            .map_err(|e| PlatformError::RawAccelWriter(e.to_string()))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(PlatformError::RawAccelWriter(format!(
                "код {:?}: {} {}",
                output.status.code(),
                stdout.trim(),
                stderr.trim()
            )));
        }
        Ok(format!(
            "RawAccel применён: {}",
            settings_json.display()
        ))
    }

    #[cfg(not(target_os = "windows"))]
    {
        Ok(format!(
            "[Linux dry-run] Профиль сохранён в {} (на Windows будет вызван {})",
            settings_json.display(),
            writer_exe.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_v161_json() {
        let out = build_or_patch_settings_json(None, 0.3594, 1.0, "sync-lol").unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["version"], "1.6.1");
        assert_eq!(v["profiles"][0]["name"], "sync-lol");
        assert!((v["profiles"][0]["Sens multiplier"].as_f64().unwrap() - 0.3594).abs() < 1e-6);
        assert!((v["profiles"][0]["Y/X output DPI ratio"].as_f64().unwrap() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn patches_existing_json_and_preserves_unknown_fields() {
        let existing = r#"{
            "version": "1.6.1",
            "customUserNote": "keep-me",
            "profiles": [
                {
                    "name": "MyCustom",
                    "Sens multiplier": 1.0,
                    "Y/X output DPI ratio": 1.0,
                    "Degrees of rotation": 2.5
                }
            ]
        }"#;
        let out = build_or_patch_settings_json(Some(existing), 0.4792, 0.75, "ignored").unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["customUserNote"], "keep-me");
        assert_eq!(v["profiles"][0]["name"], "MyCustom");
        assert_eq!(v["profiles"][0]["Degrees of rotation"], 2.5);
        assert!((v["profiles"][0]["Sens multiplier"].as_f64().unwrap() - 0.4792).abs() < 1e-6);
        assert!((v["profiles"][0]["Y/X output DPI ratio"].as_f64().unwrap() - 0.75).abs() < 1e-6);
    }
}
