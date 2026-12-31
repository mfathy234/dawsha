//! Settings export and import with strict envelope checks and path confinement.

mod words;

use crate::settings::{self, Settings};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use words::preview_lines;

/// Maximum settings export size accepted by the window.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Every setting a file carries in both directions. Anything else in a file is left out and named.
pub(crate) const KEYS: &[&str] = &[
    "projects",
    "layouts",
    "savedPrompts",
    "highlights",
    "homeLayout",
    "accounts",
    "warnUsageLimits",
    "limitLineLength",
    "terminalSpacing",
    "fontLigatures",
    "showTerminalImages",
    "readingOnScroll",
    "appearance",
    "hiddenPages",
    "autoUpdateCheck",
    "fontSize",
    "uiFont",
    "codeFont",
    "arabicFont",
    "theme",
    "accent",
    "themeAccent",
    "lantern",
    "confirmClose",
    "notifyNeeds",
    "notificationSound",
    "notifyLongCommands",
    "notifyTodoDone",
    "notifyTodoStuck",
    "tidyFinishedSessions",
    "catchUp",
    "startHidden",
    "recordSessions",
    "recordDay",
    "chatSearch",
    "companionEnabled",
    "companion",
    "newsShow",
    "newsWhere",
    "workshopView",
    "workshopLook",
    "workshopScenery",
    "workshopLight",
    "showAllPorts",
    "boardFilters",
    "miniFolded",
    "miniCompact",
    "miniIdleOpen",
    "agentStatus",
    "keybindings",
    "paletteShortcut",
    "snapWindowKey",
    "showRecap",
    "keepAwake",
    "liveActivityMotion",
    "reduceMotion",
    "shellDrawerHeight",
    "sessionsLayout",
    "gridStyle",
    "focusMovesSelected",
    "dimOtherPanes",
    "sidePanel",
    "sidebarSort",
    "sidebarHideEmpty",
    "sidebarCollapsed",
    "finishedOpenProjects",
    "colorSessionsByTag",
    "warnSharedFile",
];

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
    /// The Replace choice, offered when the file has lists that can take the place of the ones here.
    pub replacing: Option<Box<Replacing>>,
}

/// What Replace would save instead of Merge, and what it asks first.
#[derive(Debug, Clone, PartialEq)]
pub struct Replacing {
    pub settings: Settings,
    /// Names everything that is overwritten.
    pub warning: String,
    /// The confirm button, which counts what is removed.
    pub button: String,
    /// Replace is the picked choice.
    pub chosen: bool,
    /// The confirmation is open.
    pub asking: bool,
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
    crate::settings_import::strip_for_export(&mut data);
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
    let base = object_of(current)?;
    let baseline = settings::parse(&Value::Object(base.clone()).to_string()).1;
    let merge = crate::settings_import::plan(&base, data, false)?;
    let mut imported = read_back(&merge.object, &baseline)?;
    let kept_off = keep_agents_strict(current, &mut imported);
    let replace = if merge.can_replace {
        let plan = crate::settings_import::plan(&base, data, true)?;
        let mut settings = read_back(&plan.object, &baseline)?;
        keep_agents_strict(current, &mut settings);
        Some((plan, settings))
    } else {
        None
    };
    let before = Value::Object(base);
    let after = Value::Object(object_of(&imported)?);
    let replaced = replace
        .as_ref()
        .map(|(_, settings)| object_of(settings).map(Value::Object))
        .transpose()?;
    let differs = |key: &&&str| {
        before.get(**key) != after.get(**key)
            || replaced
                .as_ref()
                .is_some_and(|other| before.get(**key) != other.get(**key))
    };
    let changed = KEYS
        .iter()
        .filter(differs)
        .map(|key| (*key).to_string())
        .collect::<Vec<_>>();
    let shown = changed
        .iter()
        .filter(|key| !matches!(key.as_str(), "projects" | "layouts"))
        .filter(|key| before.get(key.as_str()) != after.get(key.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let mut lines = merge.lines;
    lines.extend(preview_lines(current, &imported, &shown)?);
    if kept_off {
        lines.push(AGENT_CONTROL_KEPT_OFF.to_string());
    }
    if !merge.left_out.is_empty() {
        lines.push(format!("Left out: {}.", merge.left_out.join(", ")));
    }
    Ok(ImportPreview {
        path: resolved,
        settings: imported,
        base: Box::new(current.clone()),
        provided: data.keys().cloned().collect(),
        changed,
        lines,
        replacing: replace.map(|(plan, settings)| {
            Box::new(Replacing {
                settings,
                warning: plan.warning,
                button: plan.button,
                chosen: false,
                asking: false,
            })
        }),
    })
}

fn object_of(settings: &Settings) -> Result<Map<String, Value>, String> {
    serde_json::from_str::<Value>(&settings::to_json(settings))
        .ok()
        .and_then(|value| value.as_object().cloned())
        .ok_or_else(|| "The settings could not be compared.".to_string())
}

/// Parses the planned settings; a warning this PC's own file does not already raise refuses the file.
fn read_back(object: &Map<String, Value>, baseline: &[String]) -> Result<Settings, String> {
    let (settings, warnings) = settings::parse(&Value::Object(object.clone()).to_string());
    match warnings.into_iter().find(|w| !baseline.contains(w)) {
        Some(warning) => Err(warning),
        None => Ok(settings),
    }
}

/// An import never lets an agent do more than it may here; true when the file asked for control.
fn keep_agents_strict(current: &Settings, imported: &mut Settings) -> bool {
    let here = current.agent_status;
    let file = &mut imported.agent_status;
    let kept_off = file.control && !here.control;
    file.control &= here.control;
    file.claude &= here.claude;
    file.codex &= here.codex;
    file.agy &= here.agy;
    file.ask_open |= here.ask_open;
    file.ask_prompt |= here.ask_prompt;
    kept_off
}

/// Applies only imported changes whose current value still matches the preview baseline.
pub fn apply_import(current: &Settings, preview: &ImportPreview) -> Result<Settings, String> {
    let chosen = match preview.replacing.as_deref() {
        Some(replacing) if replacing.chosen => &replacing.settings,
        _ => &preview.settings,
    };
    let mut target = object_of(current)?;
    let base = object_of(&preview.base)?;
    let incoming = object_of(chosen)?;
    for key in &preview.changed {
        if target.get(key) == base.get(key) {
            if let Some(value) = incoming.get(key) {
                target.insert(key.clone(), value.clone());
            }
        }
    }
    let (merged, warnings) = settings::parse(&Value::Object(target).to_string());
    // Entries already in this PC's file that cannot be read stay there and do not stop an import.
    let unread = crate::automation::saved::UNREAD_WARNING;
    if warnings.iter().all(|warning| warning.ends_with(unread)) {
        Ok(merged)
    } else {
        Err("The imported settings could not be applied safely.".into())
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
