//! Settings export and import with strict envelope checks and path confinement.

use crate::settings::{self, Settings};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Maximum settings export size accepted by the window.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
const KEYS: &[&str] = &[
    "shell",
    "fontSize",
    "uiFont",
    "codeFont",
    "arabicFont",
    "theme",
    "accent",
    "confirmClose",
    "folder",
    "recentFolders",
    "notifyNeeds",
    "notificationSound",
    "catchUp",
    "startHidden",
    "clipboardHistory",
    "recordSessions",
    "companionEnabled",
    "miniBounds",
    "miniHidden",
    "miniFolded",
    "miniCompact",
    "miniIdleOpen",
    "worktreeSetup",
    "pullRequests",
    "runCommands",
];

/// A validated import ready to preview in Settings.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportPreview {
    /// The canonical file that was selected.
    pub path: PathBuf,
    /// The validated settings that Apply will save.
    pub settings: Settings,
    /// Setting keys whose values differ from the current settings.
    pub changed: Vec<String>,
}

/// Writes a versioned export to a selected file inside its canonical parent directory.
pub fn export_to(path: &Path, settings: &Settings) -> Result<PathBuf, String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Choose a folder for the settings export.".to_string())?;
    let root = parent
        .canonicalize()
        .map_err(|_| "The export folder could not be opened.".to_string())?;
    let name = path
        .file_name()
        .ok_or_else(|| "Choose a file name for the settings export.".to_string())?;
    let target = root.join(name);
    let write_target = if target.exists() {
        let resolved = target
            .canonicalize()
            .map_err(|_| "The existing export file could not be opened.".to_string())?;
        if !resolved.starts_with(&root) {
            return Err("The export file points outside the selected folder.".into());
        }
        resolved
    } else {
        target
    };
    let envelope = json!({
        "app": "dawsha",
        "kind": "settings-export",
        "version": 1,
        "appVersion": env!("CARGO_PKG_VERSION"),
        "exportedAt": crate::services::now_millis().to_string(),
        "data": serde_json::from_str::<Value>(&settings::to_json(settings))
            .map_err(|_| "The settings could not be encoded for export.".to_string())?
    });
    let text = serde_json::to_vec_pretty(&envelope)
        .map_err(|_| "The settings could not be encoded for export.".to_string())?;
    fs::write(&write_target, text)
        .map_err(|_| "The settings export could not be saved.".to_string())?;
    Ok(write_target)
}

/// Reads and validates an export, resolving symlinks before enforcing its selected-folder boundary.
pub fn read_import(path: &Path, current: &Settings) -> Result<ImportPreview, String> {
    let selected_parent = path
        .parent()
        .ok_or_else(|| "The selected settings file has no parent folder.".to_string())?
        .canonicalize()
        .map_err(|_| "The selected settings folder could not be opened.".to_string())?;
    let resolved = path
        .canonicalize()
        .map_err(|_| "The selected settings file could not be opened.".to_string())?;
    if !resolved.starts_with(&selected_parent) {
        return Err("The settings file points outside the selected folder.".into());
    }
    let metadata = fs::metadata(&resolved)
        .map_err(|_| "The selected settings file could not be read.".to_string())?;
    if metadata.len() > MAX_BYTES {
        return Err("This settings file is too large (over 2 MB).".into());
    }
    let text = fs::read_to_string(&resolved)
        .map_err(|_| "The selected settings file is not readable text.".to_string())?;
    let envelope: Value = serde_json::from_str(&text)
        .map_err(|_| "This settings file is not valid JSON.".to_string())?;
    if envelope.get("app").and_then(Value::as_str) != Some("dawsha")
        || envelope.get("kind").and_then(Value::as_str) != Some("settings-export")
        || envelope.get("version").and_then(Value::as_u64) != Some(1)
    {
        return Err("This file is not a settings export that Dawsha can read.".into());
    }
    let data = envelope
        .get("data")
        .and_then(Value::as_object)
        .ok_or_else(|| "The settings export has no valid data section.".to_string())?;
    if data.keys().any(|key| !KEYS.contains(&key.as_str())) {
        return Err("The settings export contains an unknown setting.".into());
    }
    let run_count = data
        .get("runCommands")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let (imported, warnings) = settings::parse(&Value::Object(data.clone()).to_string());
    if !warnings.is_empty() || imported.run_commands.len() != run_count {
        return Err(warnings
            .first()
            .cloned()
            .unwrap_or_else(|| "The settings export contains an invalid saved command.".into()));
    }
    let before: Value = serde_json::from_str(&settings::to_json(current))
        .map_err(|_| "The current settings could not be compared.".to_string())?;
    let after: Value = serde_json::from_str(&settings::to_json(&imported))
        .map_err(|_| "The imported settings could not be compared.".to_string())?;
    let changed = KEYS
        .iter()
        .filter(|key| before.get(**key) != after.get(**key))
        .map(|key| (*key).to_string())
        .collect();
    Ok(ImportPreview {
        path: resolved,
        settings: imported,
        changed,
    })
}

/// A suggested export folder, using the Windows Documents folder first.
pub fn suggested_folder(env: impl Fn(&str) -> Option<String>) -> PathBuf {
    env("USERPROFILE")
        .or_else(|| env("HOME"))
        .filter(|path| !path.is_empty())
        .map_or_else(
            || PathBuf::from("."),
            |path| PathBuf::from(path).join("Documents"),
        )
}
