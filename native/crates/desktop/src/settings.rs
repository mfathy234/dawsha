//! This module provides functionality for parsing and serializing application settings.

use dawsha_services::run_commands::{sanitize_run_overrides, RunOverride};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Represents the visual theme of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

/// Application configuration settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub shell: Option<String>,
    pub font_size: f32,
    pub theme: Theme,
    pub confirm_close: bool,
    /// The folder new sessions start in; None is the supervisor's own folder.
    pub folder: Option<String>,
    /// Folders used before, most recent first (at most [`RECENT_CAP`]).
    pub recent_folders: Vec<String>,
    /// Whether a session that needs the user shows a Windows notification.
    pub notify_needs: bool,
    /// Whether sessions started from now on are recorded by the supervisor.
    pub record_sessions: bool,
    /// Whether Pip, the companion, is shown in the main window and the Mini window.
    pub companion: bool,
    /// Where the Mini window was last left, in window pixels; None uses the default place.
    pub mini_bounds: Option<MiniBounds>,
    /// The setup command run in a new worktree of each folder, keyed by folder (Electron's per-project `worktreeSetup`).
    pub worktree_setup: BTreeMap<String, String>,
    /// Folders whose merge-when-green the person already agreed to, so it is asked once per folder.
    pub merge_confirmed: BTreeSet<String>,
    /// The local run commands the user saved for each checkout, kept under `runCommands` as Electron keeps them.
    pub run_commands: Vec<RunOverride>,
}

/// A window's place and size in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MiniBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// How many recent folders are kept.
pub const RECENT_CAP: usize = 8;

impl Default for Settings {
    fn default() -> Self {
        Self {
            shell: None,
            font_size: 14.0,
            theme: Theme::Dark,
            confirm_close: true,
            folder: None,
            recent_folders: Vec::new(),
            notify_needs: true,
            record_sessions: false,
            companion: true,
            mini_bounds: None,
            worktree_setup: BTreeMap::new(),
            merge_confirmed: BTreeSet::new(),
            run_commands: Vec::new(),
        }
    }
}

/// How long a worktree setup command may be, in characters (the same limit as Electron's editor).
pub const SETUP_COMMAND_MAX: usize = 8000;

/// Saves the current folder's setup command, trimming it and removing the entry when it is blank.
pub fn save_setup_command(
    settings: &mut Settings,
    folder: &str,
    command: &str,
) -> Result<(), String> {
    let trimmed = command.trim();
    if trimmed.chars().count() > SETUP_COMMAND_MAX {
        return Err("Setup command must be 8,000 characters or fewer.".into());
    }
    if trimmed.is_empty() {
        settings.worktree_setup.remove(folder);
    } else {
        settings
            .worktree_setup
            .insert(folder.to_string(), trimmed.to_string());
    }
    Ok(())
}

/// Parses a JSON string into a `Settings` struct, collecting warnings for invalid values.
pub fn parse(text: &str) -> (Settings, Vec<String>) {
    let mut settings = Settings::default();
    let mut warnings = Vec::new();

    if text.trim().is_empty() {
        return (settings, warnings);
    }

    let val = match serde_json::from_str::<Value>(text) {
        Ok(v) => v,
        Err(_) => {
            return (
                Settings::default(),
                vec!["Invalid JSON structure".to_string()],
            );
        }
    };

    let obj = match val.as_object() {
        Some(o) => o,
        None => {
            return (
                Settings::default(),
                vec!["JSON must be an object".to_string()],
            );
        }
    };

    if let Some(v) = obj.get("shell") {
        match v {
            Value::String(s) => {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    settings.shell = Some(trimmed.to_string());
                } else {
                    settings.shell = None;
                    warnings.push("Shell must be a non-empty string".into());
                }
            }
            Value::Null => {
                settings.shell = None;
            }
            _ => {
                settings.shell = None;
                warnings.push("Shell must be a non-empty string".into());
            }
        }
    }

    if let Some(v) = obj.get("fontSize") {
        match v.as_f64() {
            Some(f) => {
                let clamped = f.clamp(8.0, 32.0);
                if clamped != f {
                    warnings.push("fontSize was out of range and was clamped".into());
                }
                settings.font_size = clamped as f32;
            }
            None => {
                warnings.push("fontSize must be a number".into());
                // settings.font_size remains default 14.0
            }
        }
    }

    if let Some(v) = obj.get("theme") {
        match v.as_str() {
            Some(s) => {
                let lower = s.to_lowercase();
                if lower == "dark" {
                    settings.theme = Theme::Dark;
                } else if lower == "light" {
                    settings.theme = Theme::Light;
                } else {
                    settings.theme = Theme::Dark;
                    warnings.push("Invalid theme value".into());
                }
            }
            None => {
                settings.theme = Theme::Dark;
                warnings.push("Theme must be a string".into());
            }
        }
    }

    if let Some(v) = obj.get("confirmClose") {
        match v.as_bool() {
            Some(b) => settings.confirm_close = b,
            None => {
                settings.confirm_close = true;
                warnings.push("confirmClose must be a boolean".into());
            }
        }
    }

    if let Some(v) = obj.get("folder") {
        match v {
            Value::Null => settings.folder = None,
            Value::String(s) => settings.folder = crate::recent::clean(s),
            _ => warnings.push("folder must be a string".into()),
        }
    }

    if let Some(v) = obj.get("notifyNeeds") {
        match v.as_bool() {
            Some(b) => settings.notify_needs = b,
            None => warnings.push("notifyNeeds must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("recordSessions") {
        match v.as_bool() {
            Some(b) => settings.record_sessions = b,
            None => warnings.push("recordSessions must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("recentFolders") {
        match v.as_array() {
            Some(items) => {
                let names: Vec<&str> = items.iter().filter_map(Value::as_str).collect();
                if names.len() != items.len() {
                    warnings.push("recentFolders must only hold strings".into());
                }
                // Oldest first, so the first entry ends up most recent.
                settings.recent_folders = names.iter().rev().fold(Vec::new(), |list, name| {
                    crate::recent::push(&list, name, RECENT_CAP)
                });
            }
            None => warnings.push("recentFolders must be a list".into()),
        }
    }

    if let Some(v) = obj.get("companionEnabled") {
        match v.as_bool() {
            Some(b) => settings.companion = b,
            None => warnings.push("companionEnabled must be a boolean".into()),
        }
    }

    if let Some(v) = obj.get("miniBounds") {
        match v {
            Value::Null => settings.mini_bounds = None,
            _ => match parse_bounds(v) {
                Some(bounds) => settings.mini_bounds = Some(bounds),
                None => warnings.push("miniBounds must hold x, y, width and height numbers".into()),
            },
        }
    }

    if let Some(v) = obj.get("worktreeSetup") {
        match v.as_object() {
            Some(entries) => settings.worktree_setup = parse_setup(entries, &mut warnings),
            None => warnings.push("worktreeSetup must be an object".into()),
        }
    }

    if let Some(v) = obj.get("pullRequests") {
        match v.as_object() {
            Some(entries) => settings.merge_confirmed = parse_confirmed(entries),
            None => warnings.push("pullRequests must be an object".into()),
        }
    }

    if let Some(v) = obj.get("runCommands") {
        if v.is_array() {
            settings.run_commands = sanitize_run_overrides(v);
        } else {
            warnings.push("runCommands must be a list".into());
        }
    }

    (settings, warnings)
}

/// The setup commands by folder: blank commands and folders are dropped, and an over-long command is dropped with a warning.
fn parse_setup(
    entries: &Map<String, Value>,
    warnings: &mut Vec<String>,
) -> BTreeMap<String, String> {
    let mut commands = BTreeMap::new();
    for (folder, raw) in entries {
        let Some(folder) = crate::recent::clean(folder) else {
            continue;
        };
        let Some(command) = raw.as_str().map(str::trim).filter(|text| !text.is_empty()) else {
            continue;
        };
        if command.chars().count() > SETUP_COMMAND_MAX {
            warnings.push(format!(
                "The worktree setup for {folder} is too long and was ignored"
            ));
            continue;
        }
        commands.insert(folder, command.to_string());
    }
    commands
}

/// The folders whose pull request settings say the merge was confirmed once.
fn parse_confirmed(entries: &Map<String, Value>) -> BTreeSet<String> {
    entries
        .iter()
        .filter(|(_, raw)| raw.get("mergeConfirmed").and_then(Value::as_bool) == Some(true))
        .filter_map(|(folder, _)| crate::recent::clean(folder))
        .collect()
}

/// Reads a saved window place; the size must be positive and every number finite.
fn parse_bounds(value: &Value) -> Option<MiniBounds> {
    let read = |key: &str| value.get(key).and_then(Value::as_f64).map(|n| n as f32);
    let (x, y, width, height) = (read("x")?, read("y")?, read("width")?, read("height")?);
    let finite = [x, y, width, height].iter().all(|n| n.is_finite());
    (finite && width > 0.0 && height > 0.0).then_some(MiniBounds {
        x,
        y,
        width,
        height,
    })
}

/// Serializes the `Settings` struct into a pretty-printed JSON string.
pub fn to_json(settings: &Settings) -> String {
    let pull_requests: Map<String, Value> = settings
        .merge_confirmed
        .iter()
        .map(|folder| (folder.clone(), json!({ "mergeConfirmed": true })))
        .collect();
    let theme_str = match settings.theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
    };

    let val = json!({
        "shell": settings.shell,
        "fontSize": settings.font_size,
        "theme": theme_str,
        "confirmClose": settings.confirm_close,
        "folder": settings.folder,
        "recentFolders": settings.recent_folders,
        "notifyNeeds": settings.notify_needs,
        "recordSessions": settings.record_sessions,
        "companionEnabled": settings.companion,
        "miniBounds": settings.mini_bounds.map(|b| json!({
            "x": b.x,
            "y": b.y,
            "width": b.width,
            "height": b.height
        })),
        "worktreeSetup": settings.worktree_setup,
        "pullRequests": pull_requests,
        "runCommands": run_overrides_json(&settings.run_commands)
    });

    serde_json::to_string_pretty(&val).unwrap_or_default()
}

/// The saved local commands in the shape the settings file keeps them.
pub(crate) fn run_overrides_json(entries: &[RunOverride]) -> Value {
    Value::Array(
        entries
            .iter()
            .map(|entry| {
                let commands: Vec<Value> = entry
                    .commands
                    .iter()
                    .map(|command| {
                        json!({
                            "id": command.id,
                            "name": command.name,
                            "cwd": command.cwd,
                            "shellCommand": command.shell_command
                        })
                    })
                    .collect();
                json!({
                    "projectId": entry.project_id,
                    "folder": entry.folder,
                    "commands": commands
                })
            })
            .collect(),
    )
}
