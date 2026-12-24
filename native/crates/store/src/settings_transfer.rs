//! Settings export and import as a versioned JSON file. The caller picks the path; this module only reads and writes that file.
use crate::atomic::write_atomic;
use crate::clock::{iso_utc, utc_date_time};
use serde_json::{json, Map, Value};
use std::io;
use std::path::Path;
use std::time::SystemTime;

/// The `app` field every export carries.
pub const TRANSFER_APP: &str = "dawsha";
/// The `kind` field of a settings export.
pub const TRANSFER_KIND: &str = "settings-export";
/// The only export format version this build reads and writes.
pub const TRANSFER_VERSION: u64 = 1;
/// Largest file accepted on import.
pub const TRANSFER_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// Settings keys that travel in a file. Every other key stays on the PC that wrote it.
pub const INCLUDED_KEYS: &[&str] = &[
    "agentStatus",
    "companion",
    "projects",
    "layouts",
    "highlights",
    "theme",
    "keybindings",
    "paletteShortcut",
    "sessionsLayout",
    "gridStyle",
    "filesEditor",
    "appearance",
    "focusMovesSelected",
    "recordings",
    "sessionInfo",
    "warnUsageLimits",
    "showAllPorts",
    "accounts",
    "catchUp",
    "autoUpdateCheck",
    "sidebarCollapsed",
    "sidebarSort",
    "sidebarHideEmpty",
    "railShowEmpty",
    "dimOtherPanes",
    "liveActivityMotion",
    "showRecap",
    "sleepHiddenTerminals",
    "shellDrawerHeight",
    "notifyLongCommands",
    "notifyTodoDone",
    "notifyTodoStuck",
    "showTerminalImages",
    "fontLigatures",
    "readingOnScroll",
    "limitLineLength",
    "colorSessionsByTag",
    "sidebarWidth",
    "othersCollapsed",
    "sidePanel",
    "homeLayout",
    "savedPrompts",
    "relayInMenu",
];

const LIST_KEYS: &[&str] = &["projects", "layouts"];
const OBJECT_KEYS: &[&str] = &[
    "highlights",
    "theme",
    "keybindings",
    "recordings",
    "sessionInfo",
    "appearance",
    "accounts",
    "agentStatus",
    "homeLayout",
];
const BOOLEAN_KEYS: &[&str] = &[
    "autoUpdateCheck",
    "sidebarCollapsed",
    "sidebarHideEmpty",
    "railShowEmpty",
    "dimOtherPanes",
    "liveActivityMotion",
    "showRecap",
    "sleepHiddenTerminals",
    "limitLineLength",
    "notifyLongCommands",
    "notifyTodoDone",
    "notifyTodoStuck",
    "showTerminalImages",
    "fontLigatures",
    "readingOnScroll",
    "colorSessionsByTag",
    "othersCollapsed",
    "focusMovesSelected",
    "warnUsageLimits",
    "showAllPorts",
    "catchUp",
];
const WORKTREE_SETUP: &str = "worktreeSetup";
const APP_VERSION_LIMIT: usize = 40;
const NOT_DAWSHA: &str = "This file was not exported by Dawsha.";
const TOO_LARGE: &str = "This file is too large to be a Dawsha settings export (over 2 MB).";
const READ_FAILED: &str = "Could not read the settings file.";

/// What an import file holds after it is checked: the included settings, and the export's own stamps.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedTransfer {
    /// The included settings only, with the theme reduced to its id and accent.
    pub data: Map<String, Value>,
    /// The app version that wrote the file, cut to 40 characters.
    pub app_version: String,
    /// The export time as written, cut to 40 characters.
    pub exported_at: String,
}

/// Writes `settings` to `path` as a settings export, pretty-printed, replacing any file already there.
pub fn export_settings(
    path: &Path,
    settings: &Value,
    app_version: &str,
    now: SystemTime,
) -> io::Result<()> {
    let envelope = build_envelope(settings, app_version, now);
    let text = serde_json::to_string_pretty(&envelope).map_err(io::Error::other)?;
    write_atomic(path, text.as_bytes())
}

/// The export envelope for `settings`: app, kind, version, UTC export time, app version and the included data.
pub fn build_envelope(settings: &Value, app_version: &str, now: SystemTime) -> Value {
    json!({
        "app": TRANSFER_APP,
        "kind": TRANSFER_KIND,
        "version": TRANSFER_VERSION,
        "exportedAt": iso_utc(now),
        "appVersion": app_version,
        "data": build_transfer_data(settings),
    })
}

/// The included keys of `settings`, with the theme reduced to its id and accent and worktree setup commands removed.
pub fn build_transfer_data(settings: &Value) -> Value {
    let mut data = Map::new();
    for key in INCLUDED_KEYS {
        if let Some(value) = settings.get(*key) {
            data.insert((*key).to_string(), value.clone());
        }
    }
    if let Some(theme) = settings.get("theme") {
        data.insert("theme".to_string(), theme_data(theme));
    }
    if let Some(projects) = settings.get("projects") {
        data.insert("projects".to_string(), projects_without_setup(projects));
    }
    Value::Object(data)
}

/// The file name for an export made at `now`, such as `dawsha-settings-2026-10-05.json`.
pub fn transfer_file_name(now: SystemTime) -> String {
    let date = utc_date_time(now);
    format!(
        "dawsha-settings-{:04}-{:02}-{:02}.json",
        date.year, date.month, date.day
    )
}

/// Reads and checks the settings export at `path`. Files over 2 MB and unreadable files are refused.
pub fn read_settings_import(path: &Path) -> Result<ParsedTransfer, String> {
    let size = std::fs::metadata(path)
        .map_err(|_| READ_FAILED.to_string())?
        .len();
    if size > TRANSFER_MAX_BYTES {
        return Err(TOO_LARGE.to_string());
    }
    let text = std::fs::read_to_string(path).map_err(|_| READ_FAILED.to_string())?;
    parse_transfer(&text)
}

/// Checks the text of a settings export and returns its included settings, or the first problem as a plain sentence.
pub fn parse_transfer(text: &str) -> Result<ParsedTransfer, String> {
    if u64::try_from(text.len()).unwrap_or(u64::MAX) > TRANSFER_MAX_BYTES {
        return Err(TOO_LARGE.to_string());
    }
    let raw: Value =
        serde_json::from_str(text).map_err(|_| "This file is not valid JSON.".to_string())?;
    let Some(raw) = raw.as_object() else {
        return Err(NOT_DAWSHA.to_string());
    };
    if raw.get("app").and_then(Value::as_str) != Some(TRANSFER_APP) {
        return Err(NOT_DAWSHA.to_string());
    }
    if raw.get("kind").and_then(Value::as_str) != Some(TRANSFER_KIND) {
        return Err("This is a Dawsha file, but not a settings export.".to_string());
    }
    let version = raw.get("version");
    if version.and_then(Value::as_u64) != Some(TRANSFER_VERSION) {
        return Err(format!(
            "This settings export uses version {}, which this Dawsha cannot read. Update Dawsha and try again.",
            describe_version(version)
        ));
    }
    let data = raw
        .get("data")
        .and_then(Value::as_object)
        .ok_or("The settings export has no data section.")?;
    if let Some(problem) = check_shapes(data) {
        return Err(format!("The settings export is damaged: {problem}"));
    }
    Ok(ParsedTransfer {
        data: sanitize(data),
        app_version: truncated(raw.get("appVersion")),
        exported_at: truncated(raw.get("exportedAt")),
    })
}

fn describe_version(version: Option<&Value>) -> String {
    match version {
        None => "undefined".to_string(),
        Some(value) => value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_string),
    }
}

fn truncated(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(APP_VERSION_LIMIT)
        .collect()
}

fn theme_data(theme: &Value) -> Value {
    let id = theme.get("id").cloned().unwrap_or(Value::Null);
    match theme
        .get("accent")
        .and_then(Value::as_str)
        .filter(|accent| !accent.is_empty())
    {
        Some(accent) => json!({"id": id, "accent": accent}),
        None => json!({"id": id}),
    }
}

fn projects_without_setup(projects: &Value) -> Value {
    match projects.as_array() {
        Some(list) => Value::Array(list.iter().map(project_without_setup).collect()),
        None => projects.clone(),
    }
}

fn project_without_setup(project: &Value) -> Value {
    match project.as_object() {
        Some(object) => Value::Object(
            object
                .iter()
                .filter(|(key, _)| key.as_str() != WORKTREE_SETUP)
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        ),
        None => project.clone(),
    }
}

fn sanitize(data: &Map<String, Value>) -> Map<String, Value> {
    INCLUDED_KEYS
        .iter()
        .filter_map(|key| {
            let value = data.get(*key)?;
            let cleaned = match *key {
                "theme" => theme_data(value),
                "projects" => projects_without_setup(value),
                _ => value.clone(),
            };
            Some(((*key).to_string(), cleaned))
        })
        .collect()
}

fn check_shapes(data: &Map<String, Value>) -> Option<String> {
    check_agent_status(data)
        .or_else(|| check_lists(data))
        .or_else(|| {
            first_invalid(data, OBJECT_KEYS, Value::is_object, |key| {
                format!("\"{key}\" must be an object.")
            })
        })
        .or_else(|| {
            first_invalid(data, BOOLEAN_KEYS, Value::is_boolean, |key| {
                format!("\"{key}\" must be true or false.")
            })
        })
        .or_else(|| check_text_and_choices(data))
        .or_else(|| check_numbers_and_theme(data))
}

fn check_agent_status(data: &Map<String, Value>) -> Option<String> {
    let statuses = data.get("agentStatus")?.as_object()?;
    statuses
        .values()
        .any(|value| !value.is_boolean())
        .then(|| "\"agentStatus\" preferences must be true or false.".to_string())
}

fn check_lists(data: &Map<String, Value>) -> Option<String> {
    LIST_KEYS.iter().find_map(|key| {
        let value = data.get(*key)?;
        match value.as_array() {
            None => Some(format!("\"{key}\" must be a list.")),
            Some(list) if !list.iter().all(Value::is_object) => Some(format!(
                "\"{key}\" contains an entry that is not an object."
            )),
            Some(_) => None,
        }
    })
}

fn first_invalid(
    data: &Map<String, Value>,
    keys: &[&str],
    is_valid: fn(&Value) -> bool,
    message: fn(&str) -> String,
) -> Option<String> {
    keys.iter().find_map(|key| {
        data.get(*key)
            .filter(|value| !is_valid(value))
            .map(|_| message(key))
    })
}

fn check_text_and_choices(data: &Map<String, Value>) -> Option<String> {
    if data
        .get("savedPrompts")
        .is_some_and(|value| !value.is_array())
    {
        return Some("\"savedPrompts\" must be a list.".to_string());
    }
    if data
        .get("paletteShortcut")
        .is_some_and(|value| !value.is_string())
    {
        return Some("\"paletteShortcut\" must be text.".to_string());
    }
    if data
        .get("sessionsLayout")
        .is_some_and(|value| !matches!(value.as_str(), Some("grid" | "board" | "panel")))
    {
        return Some("\"sessionsLayout\" must be grid, board or panel.".to_string());
    }
    if data
        .get("gridStyle")
        .is_some_and(|value| !matches!(value.as_str(), Some("focus" | "tiles")))
    {
        return Some("\"gridStyle\" must be focus or tiles.".to_string());
    }
    None
}

fn check_numbers_and_theme(data: &Map<String, Value>) -> Option<String> {
    let numbers = ["sidebarWidth", "shellDrawerHeight"]
        .iter()
        .find_map(|key| {
            data.get(*key)
                .filter(|value| !value.is_number())
                .map(|_| format!("\"{key}\" must be a number."))
        });
    numbers.or_else(|| {
        data.get("theme")
            .and_then(Value::as_object)
            .filter(|theme| !theme.get("id").is_some_and(Value::is_string))
            .map(|_| "\"theme.id\" must be text.".to_string())
    })
}
