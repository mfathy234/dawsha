//! Settings export and import with strict envelope checks and path confinement.

use crate::automation::saved::Automation;
use crate::settings::{self, Settings};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Maximum settings export size accepted by the window.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
const KEYS: &[&str] = &[
    "shell",
    "limitLineLength",
    "fontLigatures",
    "appearance",
    "autoUpdateCheck",
    "fontSize",
    "uiFont",
    "codeFont",
    "arabicFont",
    "theme",
    "accent",
    "confirmClose",
    "notifyNeeds",
    "notificationSound",
    "notifyLongCommands",
    "catchUp",
    "startHidden",
    "clipboardHistory",
    "recordSessions",
    "companionEnabled",
    "companion",
    "showAllPorts",
    "boardFilters",
    "miniFolded",
    "miniCompact",
    "miniIdleOpen",
    "worktreeSetup",
    "pullRequests",
    "runCommands",
    "agentStatus",
    "keybindings",
    "paletteShortcut",
    "showRecap",
    "liveActivityMotion",
    "shellDrawerHeight",
];

/// Keys an import may carry but an export never writes: the schedules of another PC.
const IMPORT_ONLY: &str = "scheduledRuns";

/// What the preview and the import result say when a file has agent control on and it is off here.
pub const AGENT_CONTROL_KEPT_OFF: &str =
    "Agent control stays off: an import never turns it on. Turn it on in Settings > Agent status.";

/// A validated import ready to preview in Settings.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportPreview {
    /// The canonical file that was selected.
    pub path: PathBuf,
    /// The validated settings that Apply will save.
    pub settings: Settings,
    /// Settings as they were when the preview opened.
    pub base: Box<Settings>,
    /// Keys present in the selected file.
    pub provided: Vec<String>,
    /// Setting keys whose imported values differ from the preview's original settings.
    pub changed: Vec<String>,
    /// Plain language changes shown before Apply.
    pub lines: Vec<String>,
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
    let mut data = serde_json::from_str::<Value>(&settings::to_json(settings))
        .map_err(|_| "The settings could not be encoded for export.".to_string())?
        .as_object()
        .cloned()
        .ok_or_else(|| "The settings could not be encoded for export.".to_string())?;
    data.retain(|key, _| KEYS.contains(&key.as_str()));
    let envelope = json!({
        "app": "dawsha",
        "kind": "settings-export",
        "version": 1,
        "appVersion": env!("CARGO_PKG_VERSION"),
        "exportedAt": crate::services::now_millis().to_string(),
        "data": Value::Object(data)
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
    if data
        .keys()
        .any(|key| !KEYS.contains(&key.as_str()) && key != IMPORT_ONLY)
    {
        return Err("The settings export contains an unknown setting.".into());
    }
    let run_count = data
        .get("runCommands")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let (mut imported, warnings) = settings::parse(&Value::Object(data.clone()).to_string());
    if !warnings.is_empty() || imported.run_commands.len() != run_count {
        return Err(warnings
            .first()
            .cloned()
            .unwrap_or_else(|| "The settings export contains an invalid saved command.".into()));
    }
    let kept_off = imported.agent_status.control && !current.agent_status.control;
    if kept_off {
        imported.agent_status.control = false;
    }
    let mut arriving = current.automation.clone();
    let added = add_off(&mut arriving, &imported.automation);
    imported.automation = arriving;
    let before: Value = serde_json::from_str(&settings::to_json(current))
        .map_err(|_| "The current settings could not be compared.".to_string())?;
    let after: Value = serde_json::from_str(&settings::to_json(&imported))
        .map_err(|_| "The imported settings could not be compared.".to_string())?;
    let provided = data.keys().cloned().collect::<Vec<_>>();
    let changed = KEYS
        .iter()
        .filter(|key| provided.iter().any(|provided| provided == **key))
        .filter(|key| before.get(**key) != after.get(**key))
        .map(|key| (*key).to_string())
        .collect::<Vec<_>>();
    let mut lines = preview_lines(current, &imported, &changed)?;
    let mut changed = changed;
    if !added.is_empty() {
        changed.push(IMPORT_ONLY.to_string());
    }
    lines.extend(
        added
            .iter()
            .map(|name| format!("Scheduled run “{name}”: add, off until you turn it on")),
    );
    if kept_off {
        lines.push(AGENT_CONTROL_KEPT_OFF.to_string());
    }
    Ok(ImportPreview {
        path: resolved,
        settings: imported,
        base: Box::new(current.clone()),
        provided,
        changed,
        lines,
    })
}

/// Applies only imported changes whose current value still matches the preview baseline.
pub fn apply_import(current: &Settings, preview: &ImportPreview) -> Result<Settings, String> {
    let mut current_json: Value = serde_json::from_str(&settings::to_json(current))
        .map_err(|_| "The current settings could not be read for import.".to_string())?;
    let base: Value = serde_json::from_str(&settings::to_json(&preview.base))
        .map_err(|_| "The preview settings could not be read for import.".to_string())?;
    let incoming: Value = serde_json::from_str(&settings::to_json(&preview.settings))
        .map_err(|_| "The imported settings could not be read for import.".to_string())?;
    let Some(target) = current_json.as_object_mut() else {
        return Err("The current settings could not be prepared for import.".into());
    };
    for key in preview.changed.iter().filter(|key| *key != IMPORT_ONLY) {
        if target.get(key) == base.get(key) {
            if let Some(value) = incoming.get(key) {
                target.insert(key.clone(), value.clone());
            }
        }
    }
    let (mut merged, warnings) = settings::parse(&current_json.to_string());
    // Entries already in this PC's file that cannot be read stay there and do not stop an import.
    let unread = crate::automation::saved::UNREAD_WARNING;
    if warnings.iter().all(|warning| warning.ends_with(unread)) {
        if preview.changed.iter().any(|key| key == IMPORT_ONLY) {
            add_off(&mut merged.automation, &preview.settings.automation);
        }
        Ok(merged)
    } else {
        Err("The imported settings could not be applied safely.".into())
    }
}

/// Adds the schedules this PC does not have yet, switched off and without the other PC's history; their names.
fn add_off(to: &mut Automation, from: &Automation) -> Vec<String> {
    let mut added = Vec::new();
    for schedule in from.schedules() {
        if to.schedule(&schedule.id).is_some() {
            continue;
        }
        let mut schedule = schedule.clone();
        schedule.enabled = false;
        schedule.last_run_at = None;
        schedule.last_checked_at = None;
        schedule.runs.clear();
        added.push(schedule.name.clone());
        to.put_schedule(schedule);
    }
    added
}

fn preview_lines(
    current: &Settings,
    incoming: &Settings,
    changed: &[String],
) -> Result<Vec<String>, String> {
    let before: Value = serde_json::from_str(&settings::to_json(current))
        .map_err(|_| "The current settings could not be compared.".to_string())?;
    let after: Value = serde_json::from_str(&settings::to_json(incoming))
        .map_err(|_| "The imported settings could not be compared.".to_string())?;
    let mut lines = Vec::new();
    for key in changed.iter().filter(|key| {
        !matches!(
            key.as_str(),
            "worktreeSetup" | "runCommands" | "agentStatus"
        )
    }) {
        let label = setting_label(key);
        lines.push(format!(
            "{label}: {} → {}",
            plain_value(before.get(key)),
            plain_value(after.get(key))
        ));
    }
    if changed.iter().any(|key| key == "agentStatus") {
        lines.extend(agent_lines(&before["agentStatus"], &after["agentStatus"]));
    }
    if changed.iter().any(|key| key == "worktreeSetup") {
        for (folder, command) in &incoming.worktree_setup {
            let previous = current.worktree_setup.get(folder);
            if previous != Some(command) {
                lines.push(format!(
                    "Worktree setup in {folder}: {}",
                    command_change(previous, command)
                ));
            }
        }
        for (folder, command) in &current.worktree_setup {
            if !incoming.worktree_setup.contains_key(folder) {
                lines.push(format!("Worktree setup in {folder}: remove “{command}”"));
            }
        }
    }
    if changed.iter().any(|key| key == "runCommands") {
        for override_set in &incoming.run_commands {
            let previous = current
                .run_commands
                .iter()
                .find(|old| old.folder == override_set.folder);
            for command in &override_set.commands {
                let old = previous
                    .and_then(|set| set.commands.iter().find(|entry| entry.id == command.id));
                let value = command.shell_command.as_str();
                let Some(old) = old else {
                    lines.push(format!(
                        "Run command “{}” in {}: add “{}”",
                        command.name, override_set.folder, value
                    ));
                    continue;
                };
                if old.shell_command != command.shell_command {
                    lines.push(format!(
                        "Run command “{}” in {}: change “{}” to “{}”",
                        command.name, override_set.folder, old.shell_command, value
                    ));
                }
            }
        }
        for override_set in &current.run_commands {
            let incoming_set = incoming
                .run_commands
                .iter()
                .find(|set| set.folder == override_set.folder);
            for command in &override_set.commands {
                if !incoming_set
                    .is_some_and(|set| set.commands.iter().any(|entry| entry.id == command.id))
                {
                    lines.push(format!(
                        "Run command “{}” in {}: remove “{}”",
                        command.name, override_set.folder, command.shell_command
                    ));
                }
            }
        }
    }
    Ok(lines)
}

/// One line per agent control switch that changes.
fn agent_lines(before: &Value, after: &Value) -> Vec<String> {
    let word = |value: &Value| if value == &json!(true) { "On" } else { "Off" };
    [
        ("agentControl", "Agent control"),
        ("agentControlClaude", "Claude may control Dawsha"),
        ("agentControlCodex", "Codex may control Dawsha"),
        ("agentControlAgy", "Antigravity may control Dawsha"),
        ("agentControlAskOpen", "Ask before an agent opens a pane"),
        (
            "agentControlAskPrompt",
            "Ask before an agent types into another",
        ),
    ]
    .iter()
    .filter(|(key, _)| before[*key] != after[*key])
    .map(|(key, label)| format!("{label}: {} → {}", word(&before[*key]), word(&after[*key])))
    .collect()
}

fn setting_label(key: &str) -> &str {
    match key {
        "shell" => "Shell",
        "fontSize" => "Terminal font size",
        "uiFont" => "Interface font",
        "codeFont" => "Code font",
        "arabicFont" => "Arabic font",
        "theme" => "Theme",
        "accent" => "Accent colour",
        "confirmClose" => "Confirm before closing sessions",
        "notifyNeeds" => "Notifications for sessions that need you",
        "notificationSound" => "Notification sound",
        "notifyLongCommands" => "Notifications for long shell commands",
        "catchUp" => "Catch-up after an absence",
        "startHidden" => "Start hidden in the tray",
        "clipboardHistory" => "Clipboard history",
        "recordSessions" => "Record sessions",
        "companionEnabled" => "Pip companion",
        "companion" => "Pip look and behaviour",
        "showAllPorts" => "Show system and background ports",
        "boardFilters" => "Board filters",
        "miniFolded" => "Fold Mini",
        "miniCompact" => "Compact Mini rows",
        "miniIdleOpen" => "Show idle sessions in Mini",
        "pullRequests" => "Pull request settings",
        "keybindings" => "Keyboard shortcuts",
        "paletteShortcut" => "Command palette shortcut",
        "appearance" => "Appearance",
        "showRecap" => "Session recap",
        "liveActivityMotion" => "Live activity motion",
        "shellDrawerHeight" => "Shell drawer height",
        _ => "Setting",
    }
}

fn plain_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "not set".into(),
        Some(Value::Bool(true)) => "On".into(),
        Some(Value::Bool(false)) => "Off".into(),
        Some(Value::String(text)) => format!("“{text}”"),
        Some(other) => other.to_string(),
    }
}

fn command_change(previous: Option<&String>, next: &str) -> String {
    match previous {
        Some(previous) => format!("change “{previous}” to “{next}”"),
        None => format!("add “{next}”"),
    }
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
