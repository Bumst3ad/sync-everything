use crate::backup::create_backup_if_missing;
use crate::{FilePatchPreview, PlatformError};
use std::fs;
use std::path::{Path, PathBuf};

const BLOCK_START: &str = "// >>> sync-everything";
const BLOCK_END: &str = "// <<< sync-everything";

/// Discovers CS2 user convars and autoexec configs in common Steam directories.
pub fn discover_cs2_configs() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut steam_roots = Vec::new();

    #[cfg(target_os = "windows")]
    {
        for root in [
            r"C:\Program Files (x86)\Steam",
            r"C:\Steam",
            r"D:\SteamLibrary",
            r"D:\Steam",
            r"E:\SteamLibrary",
            r"E:\Steam",
        ] {
            steam_roots.push(PathBuf::from(root));
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let h = PathBuf::from(home);
            steam_roots.push(h.join(".local/share/Steam"));
            steam_roots.push(h.join(".steam/steam"));
        }
    }

    for root in steam_roots {
        let userdata = root.join("userdata");
        if let Ok(entries) = fs::read_dir(&userdata) {
            for entry in entries.flatten() {
                let vcfg = entry
                    .path()
                    .join("730/local/cfg/cs2_user_convars_0_slot0.vcfg");
                if vcfg.exists() {
                    found.push(vcfg);
                }
            }
        }
        let autoexec = root.join(
            "steamapps/common/Counter-Strike Global Offensive/game/csgo/cfg/autoexec.cfg",
        );
        if autoexec.exists() {
            found.push(autoexec);
        }
    }

    found.sort();
    found.dedup();
    found
}

fn parse_sensitivity_from_line(line: &str) -> Option<f64> {
    let trimmed = line.trim();
    if trimmed.starts_with("//") {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("\"sensitivity\"") {
        trimmed["\"sensitivity\"".len()..].trim()
    } else if lower.starts_with("sensitivity ") || lower.starts_with("sensitivity\t") {
        trimmed["sensitivity".len()..].trim()
    } else {
        return None;
    };

    let token = rest
        .trim_start_matches('"')
        .split(|c: char| c == '"' || c.is_whitespace() || c == ';')
        .next()?;
    token.parse::<f64>().ok()
}

pub fn read_cs2_sensitivity(path: &Path) -> Result<Option<f64>, PlatformError> {
    let content = fs::read_to_string(path).map_err(|source| PlatformError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut last = None;
    for line in content.lines() {
        if let Some(val) = parse_sensitivity_from_line(line) {
            last = Some(val);
        }
    }
    Ok(last)
}

fn is_vcfg(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("vcfg"))
        .unwrap_or(false)
}

fn patch_vcfg_content(content: &str, new_sens: f64) -> Result<(String, Option<f64>), PlatformError> {
    let formatted = format!("{new_sens:.6}");
    let formatted = formatted.trim_end_matches('0').trim_end_matches('.');
    let mut old_val = None;
    let mut replaced = false;
    let mut out_lines = Vec::new();

    for line in content.lines() {
        if let Some(parsed) = parse_sensitivity_from_line(line) {
            old_val = Some(parsed);
            replaced = true;
            let leading_ws: String = line.chars().take_while(|c| c.is_whitespace()).collect();
            let sep = if line.contains('\t') { "\t\t" } else { " " };
            out_lines.push(format!("{leading_ws}\"sensitivity\"{sep}\"{formatted}\""));
        } else {
            out_lines.push(line.to_string());
        }
    }

    if !replaced {
        // Insert before final closing brace if present.
        if let Some(pos) = out_lines.iter().rposition(|l| l.trim() == "}") {
            out_lines.insert(pos, format!("\t\t\"sensitivity\"\t\t\"{formatted}\""));
        } else {
            out_lines.push(format!("\"sensitivity\"\t\t\"{formatted}\""));
        }
    }

    let mut result = out_lines.join("\n");
    if content.ends_with('\n') {
        result.push('\n');
    }
    Ok((result, old_val))
}

fn patch_cfg_content(content: &str, new_sens: f64) -> (String, Option<f64>) {
    let formatted = format!("{new_sens:.6}");
    let formatted = formatted.trim_end_matches('0').trim_end_matches('.');
    let old_val = content.lines().filter_map(parse_sensitivity_from_line).last();
    let block = format!("{BLOCK_START}\nsensitivity \"{formatted}\"\n{BLOCK_END}");

    if let (Some(start), Some(end_rel)) = (content.find(BLOCK_START), content.find(BLOCK_END)) {
        let end = end_rel + BLOCK_END.len();
        if end >= start {
            let mut result = String::new();
            result.push_str(&content[..start]);
            result.push_str(&block);
            result.push_str(&content[end..]);
            return (result, old_val);
        }
    }

    let mut result = content.to_string();
    if !result.is_empty() && !result.ends_with('\n') {
        result.push('\n');
    }
    if !result.is_empty() {
        result.push('\n');
    }
    result.push_str(&block);
    result.push('\n');
    (result, old_val)
}

pub fn preview_cs2_patch(path: &Path, new_sens: f64) -> Result<FilePatchPreview, PlatformError> {
    let old = if path.exists() {
        read_cs2_sensitivity(path)?
    } else {
        None
    };
    let formatted = format!("{new_sens:.4}");
    let kind = if is_vcfg(path) {
        "CS2 user convars (.vcfg)"
    } else {
        "CS2 autoexec (.cfg)"
    };
    Ok(FilePatchPreview {
        path: path.to_path_buf(),
        label: kind.to_string(),
        old_value: old.map(|v| format!("{v:.4}")),
        new_value: formatted.clone(),
        detail: if path.exists() {
            format!("sensitivity -> {formatted} (с резервной копией .bak)")
        } else {
            format!("Создаст файл с sensitivity \"{formatted}\"")
        },
    })
}

pub fn apply_cs2_patch(path: &Path, new_sens: f64) -> Result<(), PlatformError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|source| PlatformError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
    }

    let existing = if path.exists() {
        create_backup_if_missing(path)?;
        fs::read_to_string(path).map_err(|source| PlatformError::Io {
            path: path.to_path_buf(),
            source,
        })?
    } else {
        String::new()
    };

    let updated = if is_vcfg(path) {
        patch_vcfg_content(&existing, new_sens)?.0
    } else {
        patch_cfg_content(&existing, new_sens).0
    };

    fs::write(path, updated).map_err(|source| PlatformError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{backup_path, restore_backup};

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sync_everything_cs2_test_{}_{}",
            std::process::id(),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn patch_vcfg_preserves_structure_and_restores_backup() {
        let path = temp_file("cs2_user_convars_0_slot0.vcfg");
        let orig = "\"config\"\n{\n\t\"convars\"\n\t{\n\t\t\"sensitivity\"\t\t\"1.3\"\n\t\t\"fps_max\"\t\t\"400\"\n\t}\n}\n";
        fs::write(&path, orig).unwrap();

        apply_cs2_patch(&path, 3.6171).unwrap();
        let patched = fs::read_to_string(&path).unwrap();
        assert!(patched.contains("\"sensitivity\"\t\t\"3.6171\""));
        assert!(patched.contains("\"fps_max\"\t\t\"400\""));
        assert!(backup_path(&path).exists());
        assert!((read_cs2_sensitivity(&path).unwrap().unwrap() - 3.6171).abs() < 1e-6);

        restore_backup(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), orig);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn patch_autoexec_replaces_managed_block_idempotently() {
        let path = temp_file("autoexec.cfg");
        fs::write(&path, "fps_max 0\n").unwrap();

        apply_cs2_patch(&path, 2.5).unwrap();
        apply_cs2_patch(&path, 3.6171).unwrap();

        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches(BLOCK_START).count(), 1);
        assert!(text.contains("sensitivity \"3.6171\""));
        assert!(text.contains("fps_max 0"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
