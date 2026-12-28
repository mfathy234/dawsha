//! "Bring everything over from Dawsha": how the released settings become this window's settings, and
//! what the import dialog is showing.

use crate::settings::{self, Settings};
use dawsha_migrate::{json_merge, Kind, Merged, Outcome, Scan, SettingsCodec, Staged, Undone};
use serde_json::{Map, Value};

/// Released keys taken as they are named; the rest goes through the settings import's translation.
const AS_NAMED: [&str; 11] = [
    "reviewDrafts",
    "tasks",
    "homeTodos",
    "homeNotes",
    "ticketNotes",
    "keptSessions",
    "spendLimits",
    "foldedProjects",
    "scheduledRuns",
    "queuedPrompts",
    "queueAgent",
];
/// Lists the settings import already lays over the ones here without dropping any.
const PLANNED: [&str; 3] = ["projects", "layouts", "savedPrompts"];
/// Values that are one thing: merging their parts would mix two arrangements.
const WHOLE: [&str; 2] = ["homeLayout", "keybindings"];

/// The dialog's state.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    Looking,
    Found {
        scan: Box<Scan>,
        ticked: Vec<Kind>,
        can_undo: bool,
    },
    Copying,
    Done {
        outcome: Outcome,
        running: bool,
    },
    AskUndo(Vec<String>),
    Undone(Undone),
    Failed(String),
    /// Asks before Dawsha 1 is removed; it holds its name with the version.
    AskRemove(String),
    /// The same question at start, while Dawsha 1 is open.
    AskClose(String),
    Removing(String),
    Removed {
        name: String,
        note: Option<String>,
    },
    NotRemoved(String),
}

#[derive(Debug, Clone)]
pub enum ImportMsg {
    Open,
    /// The first window after Dawsha 1 updated itself to this app.
    Greet,
    Looked(Result<(Box<Scan>, bool), String>),
    Tick(Kind, bool),
    Start,
    Copied(Result<Box<Staged>, String>),
    AskUndo,
    Undo,
    AskRemove,
    Remove,
    /// Looks for a Dawsha 1 to remove at start.
    Tidy,
    Tidied(Result<Option<crate::old_app::Tidied>, String>),
    /// Dawsha 1 stays, and it is not asked about again.
    KeepBoth,
    Removed(Result<Option<String>, String>),
    Close,
}

/// The window's side of the import.
pub struct Codec;

fn object(settings: &Settings) -> Map<String, Value> {
    serde_json::from_str::<Value>(&settings::to_json(settings))
        .ok()
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

fn read(map: &Map<String, Value>) -> (Settings, Vec<String>) {
    settings::parse(&Value::Object(map.clone()).to_string())
}

fn folder_of(project: &Value) -> &str {
    project
        .get("folder")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn id_of(project: &Value) -> &str {
    project
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// Points every `projectId` under `value` at the id used here.
fn remap(value: &mut Value, ids: &[(String, String)]) {
    let renamed = |id: &str| ids.iter().find(|(old, _)| old == id).map(|(_, new)| new);
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                match inner
                    .as_str()
                    .filter(|_| key == "projectId")
                    .and_then(renamed)
                {
                    Some(new) => *inner = new.clone().into(),
                    None => remap(inner, ids),
                }
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|inner| remap(inner, ids)),
        _ => {}
    }
}

fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// The released file in this app's names and shapes, over `base`.
fn translate(
    base: &Map<String, Value>,
    released: &Map<String, Value>,
) -> Result<(Map<String, Value>, Vec<String>), String> {
    let mut data = released.clone();
    data.retain(|key, _| !AS_NAMED.contains(&key.as_str()) && key != "version");
    let plan = crate::settings_import::plan(base, &data, false)?;
    let mut out = plan.object;
    let here: Vec<(String, String)> = list(released.get("projects"))
        .iter()
        .filter_map(|theirs| {
            let mine = list(out.get("projects"))
                .iter()
                .find(|mine| crate::recent::same(folder_of(mine), folder_of(theirs)))?;
            Some((id_of(theirs).to_string(), id_of(mine).to_string()))
        })
        .collect();
    if let Some(Value::Array(projects)) = out.get_mut("projects") {
        for project in projects.iter_mut() {
            let added = !list(base.get("projects"))
                .iter()
                .any(|old| crate::recent::same(folder_of(old), folder_of(project)));
            let theirs = list(released.get("projects"))
                .iter()
                .find(|theirs| crate::recent::same(folder_of(theirs), folder_of(project)));
            if let (true, Some(project), Some(Value::Object(theirs))) =
                (added, project.as_object_mut(), theirs)
            {
                for (key, value) in theirs {
                    if !matches!(key.as_str(), "worktreeSetup" | "iconPath" | "id" | "folder") {
                        project.entry(key.clone()).or_insert_with(|| value.clone());
                    }
                }
            }
        }
    }
    for key in AS_NAMED {
        let Some(mut value) = released.get(key).cloned() else {
            continue;
        };
        remap(&mut value, &here);
        let renamed = |id: &str| {
            here.iter()
                .find(|(old, _)| old == id)
                .map_or_else(|| id.to_string(), |(_, new)| new.clone())
        };
        if key == "spendLimits" {
            if let Value::Object(limits) = value {
                value = Value::Object(
                    limits
                        .into_iter()
                        .map(|(id, v)| (renamed(&id), v))
                        .collect(),
                );
            }
        } else if key == "foldedProjects" {
            value = list(Some(&value))
                .iter()
                .filter_map(Value::as_str)
                .map(|id| Value::String(renamed(id)))
                .collect();
        }
        out.insert(key.into(), value);
    }
    if let Some(stats) = released.get("companion").and_then(|c| c.get("stats")) {
        out.insert("pipStats".into(), stats.clone());
    }
    if let Some(image) = released.get("theme").and_then(|t| t.get("image")) {
        let path = image
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !path.is_empty() && dawsha_core::local_path::is_local(std::path::Path::new(path)) {
            out.insert("backgroundImage".into(), image.clone());
        }
    }
    let left_out = plan
        .left_out
        .into_iter()
        .filter(|name| {
            !AS_NAMED.contains(&name.as_str()) && !matches!(name.as_str(), "workspace" | "version")
        })
        .collect();
    Ok((out, left_out))
}

/// An import never gives an agent more than it has here, and never makes anything start by itself.
fn keep_strict(current: &Settings, merged: &mut Settings) {
    use dawsha_accounts::{NearLimit, OpenTabs};
    let here = current.agent_status;
    let next = &mut merged.agent_status;
    next.control = here.control;
    next.claude &= here.claude;
    next.codex &= here.codex;
    next.agy &= here.agy;
    next.ask_open |= here.ask_open;
    next.ask_prompt |= here.ask_prompt;
    merged.db_grants = current.db_grants.clone();
    merged.knowledge = current.knowledge.clone();
    merged.inbox_sources = current.inbox_sources;
    merged.factory_tools = current.factory_tools.clone();
    merged.app_tools = current.app_tools;
    merged.limit_switch = current.limit_switch.clone();
    let mine = &current.account_settings;
    let theirs = &mut merged.account_settings;
    if theirs.near_limit == NearLimit::Auto && mine.near_limit != NearLimit::Auto {
        theirs.near_limit = NearLimit::Suggest;
    }
    if theirs.open_tabs == OpenTabs::Restart && mine.open_tabs != OpenTabs::Restart {
        theirs.open_tabs = OpenTabs::Ask;
    }
}

impl SettingsCodec for Codec {
    fn merge(
        &self,
        current: &Map<String, Value>,
        released: &Map<String, Value>,
    ) -> Result<Merged, String> {
        let (mine, baseline) = read(current);
        let base = object(&mine);
        if released.is_empty() {
            return Ok(Merged {
                settings: base,
                notes: Vec::new(),
            });
        }
        let defaults = object(&Settings::default());
        let (incoming, left_out) = translate(&base, released)?;
        let mut next = base.clone();
        let (mut kept, mut unread) = (Vec::new(), Vec::new());
        for (key, value) in &incoming {
            if base.get(key) == Some(value) {
                continue;
            }
            let merged = if PLANNED.contains(&key.as_str()) {
                value.clone()
            } else if WHOLE.contains(&key.as_str()) && base.get(key) != defaults.get(key) {
                kept.push(key.clone());
                continue;
            } else if WHOLE.contains(&key.as_str()) {
                value.clone()
            } else {
                json_merge::merge(key, base.get(key), defaults.get(key), value, &mut kept)
            };
            let mut trial = next.clone();
            trial.insert(key.clone(), merged);
            if read(&trial).1.iter().all(|w| baseline.contains(w)) {
                next = trial;
            } else {
                unread.push(key.clone());
            }
        }
        let (mut merged, _) = read(&next);
        keep_strict(&mine, &mut merged);
        let mut notes = Vec::new();
        kept.sort();
        kept.dedup();
        if !kept.is_empty() {
            notes.push(format!("Already set here, so kept: {}.", kept.join(", ")));
        }
        if !unread.is_empty() {
            notes.push(format!(
                "Could not be read, so left out: {}.",
                unread.join(", ")
            ));
        }
        if !left_out.is_empty() {
            notes.push(format!("Left out: {}.", left_out.join(", ")));
        }
        Ok(Merged {
            settings: object(&merged),
            notes,
        })
    }
}

/// What the dialog's tick boxes start as: everything that can be brought.
pub fn bringable(scan: &Scan) -> Vec<Kind> {
    scan.items
        .iter()
        .filter(|item| item.skipped.is_none())
        .map(|item| item.kind)
        .collect()
}

/// The name of an import's backup folder.
pub fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d-%H%M%S").to_string()
}

/// The words a count is shown with.
pub fn count_words(kind: Kind, count: usize) -> String {
    dawsha_migrate::counted(count, kind.unit())
}
