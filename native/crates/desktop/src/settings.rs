//! This module provides functionality for parsing and serializing application settings.

use serde_json::{json, Value};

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
        }
    }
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

    (settings, warnings)
}

/// Serializes the `Settings` struct into a pretty-printed JSON string.
pub fn to_json(settings: &Settings) -> String {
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
        "recordSessions": settings.record_sessions
    });

    serde_json::to_string_pretty(&val).unwrap_or_default()
}
