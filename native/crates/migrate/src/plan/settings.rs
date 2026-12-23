//! The settings file: the ticked parts of the released file, made safe, then merged by the window's codec.

use super::{Out, Planned};
use crate::files::{self, parse, JSON_MAX};
use crate::{counted, Kind};
use serde_json::{json, Map, Value};
use std::path::Path;

const FILE: &str = "settings.json";
const PROJECT_KEYS: [&str; 6] = [
    "projects",
    "layouts",
    "workspace",
    "keptSessions",
    "foldedProjects",
    "spendLimits",
];
const SCHEDULE_KEYS: [&str; 4] = [
    "scheduledRuns",
    "queuedPrompts",
    "queueConcurrency",
    "queueAgent",
];
const HELD: &str = "Brought over from Dawsha. Retry it to run it.";

pub struct Merged {
    pub settings: Map<String, Value>,
    pub notes: Vec<String>,
}

/// The window's knowledge of its own settings file.
pub trait SettingsCodec {
    /// Lays `released` over `current`. The result must be what the window itself would write, and
    /// `current` passed through with an empty `released` must give the same object.
    fn merge(
        &self,
        current: &Map<String, Value>,
        released: &Map<String, Value>,
    ) -> Result<Merged, String>;
}

pub(super) fn current(native: &Path) -> Result<Map<String, Value>, String> {
    let Some(bytes) = files::read(&native.join(FILE), JSON_MAX)? else {
        return Ok(Map::new());
    };
    match parse(&bytes, FILE) {
        Ok(Value::Object(object)) => Ok(object),
        _ => Err("The settings here are damaged and were left alone.".into()),
    }
}

fn kind_of(key: &str) -> Kind {
    if PROJECT_KEYS.contains(&key) {
        Kind::Projects
    } else if SCHEDULE_KEYS.contains(&key) {
        Kind::Schedules
    } else if key == "savedPrompts" {
        Kind::Prompts
    } else {
        Kind::Preferences
    }
}

/// Schedules arrive switched off, and a prompt that would run by itself arrives held.
fn disarm(released: &mut Map<String, Value>) {
    if let Some(Value::Array(runs)) = released.get_mut("scheduledRuns") {
        for run in runs.iter_mut().filter_map(Value::as_object_mut) {
            run.insert("enabled".into(), false.into());
        }
    }
    if let Some(Value::Array(queue)) = released.get_mut("queuedPrompts") {
        for task in queue.iter_mut().filter_map(Value::as_object_mut) {
            if task.get("state").and_then(Value::as_str) != Some("done") {
                task.insert("state".into(), "failed".into());
                task.insert("error".into(), HELD.into());
                task.remove("paneId");
            }
        }
    }
}

/// The panes that were open become a named layout, so nothing starts and nothing here is replaced.
fn open_panes_as_layout(released: &mut Map<String, Value>) {
    let Some(workspace) = released.get("workspace") else {
        return;
    };
    let panes = workspace.get("panes").and_then(Value::as_array);
    if panes.is_none_or(Vec::is_empty) {
        return;
    }
    let layout = json!({
        "id": "from-dawsha-open",
        "name": "Open in Dawsha",
        "createdAt": 0,
        "focusedIndex": workspace.get("focusedIndex").cloned().unwrap_or(json!(0)),
        "panes": panes,
    });
    let layouts = released.entry("layouts").or_insert_with(|| json!([]));
    if let Some(layouts) = layouts.as_array_mut() {
        layouts.push(layout);
    }
}

/// Merges the settings into `planned` and returns the projects the window will have afterwards.
pub(super) fn plan(
    native: &Path,
    released: &Map<String, Value>,
    kinds: &[Kind],
    codec: &dyn SettingsCodec,
    planned: &mut Planned,
) -> Result<Option<Value>, String> {
    let here = current(native)?;
    let mut file = released.clone();
    disarm(&mut file);
    open_panes_as_layout(&mut file);
    file.retain(|key, _| kinds.contains(&kind_of(key)));
    file.remove("workspace");
    let before = codec.merge(&here, &Map::new())?;
    let merged = codec.merge(&here, &file)?;
    let projects = merged.settings.get("projects").cloned();
    if merged.settings == before.settings {
        planned.lines.push("Settings: nothing new.".into());
        planned.notes.extend(merged.notes);
        return Ok(projects);
    }
    for (key, word) in [
        ("projects", "project"),
        ("layouts", "layout"),
        ("savedPrompts", "saved prompt"),
        ("scheduledRuns", "schedule (off)"),
        ("queuedPrompts", "queued prompt (held)"),
    ] {
        let size = |object: &Map<String, Value>| {
            object
                .get(key)
                .and_then(Value::as_array)
                .map_or(0, Vec::len)
        };
        let added = size(&merged.settings).saturating_sub(size(&before.settings));
        if added > 0 {
            planned
                .lines
                .push(format!("{} added", counted(added, word)));
        }
    }
    if kinds.contains(&Kind::Preferences) {
        planned.lines.push("Preferences applied".into());
    }
    planned.notes.extend(merged.notes);
    let bytes = serde_json::to_vec_pretty(&Value::Object(merged.settings))
        .map_err(|_| "The settings could not be encoded.")?;
    planned.files.push(Out {
        rel: FILE.into(),
        bytes,
    });
    Ok(projects)
}
