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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shell: None,
            font_size: 14.0,
            theme: Theme::Dark,
            confirm_close: true,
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
        "confirmClose": settings.confirm_close
    });

    serde_json::to_string_pretty(&val).unwrap_or_default()
}
