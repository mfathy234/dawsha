//! Turns the data of a settings file, native or released, into the settings to save: what is carried,
//! what is left out by name, and how projects and layouts merge or replace.

mod lists;

use crate::settings_transfer::KEYS;
use crate::system_words::THIS_PC;
use lists::{layouts, projects};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// Released keys that never enter from a file, in the words the preview uses.
const REFUSED: &[(&str, &str)] = &[
    ("fullAccess", "full access"),
    ("carryOnAfterLimit", "carrying on after a usage limit"),
    ("http", "HTTP agent access"),
    ("missionAgentAccess", "mission access for agents"),
    (
        "sessionAgentTools",
        "plan, notes, checks and database access for agents",
    ),
    ("dbAgentAllowed", "database access for agents"),
    ("knowledge", "what agents share as knowledge"),
    ("inboxSources", "the inbox's sources"),
    ("factoryTools", "inbox and runs access for agents"),
    ("appTools", "cost, release and clean-up access for agents"),
    ("orchestrator", "the Orchestrator's switches"),
    ("limitSwitch", "switching agents at a usage limit"),
    ("remoteAccess", "remote access"),
    ("remoteAccessAutoReconnect", "remote access"),
    ("presets", "presets"),
    ("agyPath", "program paths"),
    ("plantumlJarPath", "program paths"),
    ("lmStudioAddress", "local model server addresses"),
    ("ollamaAddress", "local model server addresses"),
    ("shell", "the shell program"),
    ("scheduledRuns", "scheduled runs"),
    ("queuedPrompts", "queued prompts"),
    ("runCommands", "run commands"),
    ("worktreeSetup", "worktree setup commands"),
    ("turnChecks", "checks after a reply"),
    ("triedProjects", "trying the app after a change"),
    ("pullRequests", "pull request merge settings"),
    ("clipboardHistory", "clipboard history"),
    ("snapWindow", "window pictures"),
];

/// Keys of a released file that are read under another name.
const TRANSLATED: &[&str] = &["sessionInfo", "recordings"];

const PIP_KEYS: &[&str] = &[
    "palette",
    "accessory",
    "size",
    "reacts",
    "walks",
    "recap",
    "celebrates",
    "nudges",
    "sound",
    "matchAccent",
    "quietHours",
    "quietFrom",
    "quietTo",
];

const PROJECT_KEYS: &[&str] = &[
    "id",
    "name",
    "folder",
    "defaultAgent",
    "fontSize",
    "pinned",
    "noIcon",
    "iconLetters",
    "iconSymbol",
    "color",
    "iconPath",
];

pub(crate) struct Plan {
    pub object: Map<String, Value>,
    pub lines: Vec<String>,
    pub left_out: Vec<String>,
    pub can_replace: bool,
    pub warning: String,
    pub button: String,
}

/// A project never carries its setup command, in either direction.
pub(crate) fn strip_for_export(data: &mut Map<String, Value>) {
    if let Some(Value::Array(projects)) = data.get_mut("projects") {
        for project in projects.iter_mut().filter_map(Value::as_object_mut) {
            project.retain(|key, _| PROJECT_KEYS.contains(&key.as_str()));
        }
    }
}

fn local(folder: &str) -> bool {
    let path = Path::new(folder);
    path.is_absolute() && dawsha_core::local_path::is_local(path)
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

fn named(names: &[String]) -> String {
    let more = if names.len() > 5 { ", …" } else { "" };
    match names.len() {
        0 => String::new(),
        _ => format!(" ({}{more})", names[..names.len().min(5)].join(", ")),
    }
}

/// The settings that saving `data` over `base` would give.
pub(crate) fn plan(
    base: &Map<String, Value>,
    data: &Map<String, Value>,
    replace: bool,
) -> Result<Plan, String> {
    check_shapes(data)?;
    let mut object = base.clone();
    let mut left_out = Vec::new();
    for key in data.keys() {
        let refused = REFUSED.iter().find(|(name, _)| name == key);
        if let Some((_, label)) = refused {
            left_out.push((*label).to_string());
        } else if !KEYS.contains(&key.as_str()) && !TRANSLATED.contains(&key.as_str()) {
            left_out.push(key.clone());
        }
    }
    for (key, value) in data {
        if !KEYS.contains(&key.as_str()) || REFUSED.iter().any(|(name, _)| name == key) {
            continue;
        }
        match key.as_str() {
            "projects" | "layouts" | "savedPrompts" => {}
            "theme" if value.is_object() => {
                object.insert("theme".into(), text(value, "id").into());
                object.insert("themeAccent".into(), text(value, "accent").into());
            }
            "companion" => {
                if let Some(on) = value.get("enabled").and_then(Value::as_bool) {
                    object.insert("companionEnabled".into(), on.into());
                }
                overlay(&mut object, key, value, |name| PIP_KEYS.contains(&name));
            }
            "sidePanel" | "appearance" | "agentStatus" => {
                overlay(&mut object, key, value, |_| true)
            }
            _ => {
                object.insert(key.clone(), value.clone());
            }
        }
    }
    // Dawsha 1 keeps Ember with the appearance; it paints over the theme's swatch.
    if let Some(accent) = data
        .get("appearance")
        .map(|appearance| text(appearance, "accent"))
        .filter(|accent| !accent.is_empty())
    {
        let accent = if accent == "ember" { "ember" } else { "" };
        object.insert("accent".into(), accent.into());
    }
    if let Some(info) = data.get("sessionInfo") {
        for (from, to) in [
            ("notifications", "notifyNeeds"),
            ("sound", "notificationSound"),
        ] {
            if let Some(on) = info.get(from).and_then(Value::as_bool) {
                object.insert(to.into(), on.into());
            }
        }
    }
    if let Some(recordings) = data.get("recordings") {
        if let Some(on) = recordings.get("enabled").and_then(Value::as_bool) {
            object.insert("recordSessions".into(), on.into());
        }
        left_out.push("recording limits".into());
    }

    let mut lines = Vec::new();
    let mut removed = Vec::new();
    let mut ids = BTreeMap::new();
    if data.contains_key("projects") {
        let outcome = projects(
            list(base.get("projects")),
            list(data.get("projects")),
            replace,
        );
        ids = outcome.ids;
        removed = outcome.removed;
        if outcome.total > 0 {
            lines.push(format!(
                "{} ({} new, {} already here)",
                plural(outcome.total, "project"),
                outcome.added,
                outcome.total - outcome.added
            ));
        }
        if outcome.missing > 0 {
            lines.push(format!(
                "{} not found on {THIS_PC}",
                plural(outcome.missing, "folder")
            ));
        }
        if outcome.refused > 0 {
            left_out.push(format!(
                "{} that are not on {THIS_PC}'s drives",
                plural(outcome.refused, "project folder")
            ));
        }
        if outcome.setups > 0 {
            left_out.push("worktree setup commands".into());
        }
        object.insert("projects".into(), outcome.kept.into());
    }
    let mut overwritten_layouts = Vec::new();
    if data.contains_key("layouts") || (replace && data.contains_key("projects")) {
        let here = list(base.get("layouts"));
        if replace {
            overwritten_layouts = here.iter().map(|l| text(l, "name").to_string()).collect();
        }
        let start = if replace { &[][..] } else { here };
        let (layouts, added) = layouts(start, list(data.get("layouts")), &ids);
        let total = list(data.get("layouts")).len();
        if total > 0 {
            lines.push(format!("{} ({added} new)", plural(total, "layout")));
        }
        object.insert("layouts".into(), layouts.into());
    }
    let mut dropped_prompts = Vec::new();
    if let Some(incoming) = data.get("savedPrompts") {
        let here = crate::saved_prompts::sanitize(base.get("savedPrompts").unwrap_or(&Value::Null));
        let file = crate::saved_prompts::sanitize(incoming);
        let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
        let next = if replace {
            dropped_prompts = here
                .iter()
                .filter(|old| !file.contains(old))
                .map(|old| old.name.clone())
                .collect();
            file
        } else {
            let mut next = here;
            for mut prompt in file {
                if next.iter().any(|old| same(&old.name, &prompt.name)) {
                    continue;
                }
                while next.iter().any(|old| old.id == prompt.id) {
                    prompt.id.push('-');
                }
                next.push(prompt);
            }
            next
        };
        object.insert("savedPrompts".into(), crate::saved_prompts::to_value(&next));
    }
    let mut seen = HashSet::new();
    left_out.retain(|name| seen.insert(name.clone()));

    let can_replace = ["projects", "layouts", "savedPrompts"]
        .iter()
        .any(|key| data.contains_key(*key));
    let warning = format!(
        "This replaces your projects, layouts and saved prompts with the ones in the file. \
Removed or overwritten: {}{}, {}{}, {}{}. Folders on disk are not touched and open sessions keep running. \
This cannot be undone.",
        plural(removed.len(), "project"),
        named(&removed),
        plural(overwritten_layouts.len(), "layout"),
        named(&overwritten_layouts),
        plural(dropped_prompts.len(), "saved prompt"),
        named(&dropped_prompts),
    );
    let mut button = format!(
        "Replace and remove {}, {}",
        plural(removed.len(), "project"),
        plural(overwritten_layouts.len(), "layout")
    );
    if !dropped_prompts.is_empty() {
        button.push_str(&format!(", {}", plural(dropped_prompts.len(), "prompt")));
    }
    Ok(Plan {
        object,
        lines,
        left_out,
        can_replace,
        warning,
        button,
    })
}

/// A file whose lists or switches have the wrong shape is damaged and refused whole.
fn check_shapes(data: &Map<String, Value>) -> Result<(), String> {
    let damaged = |key: &str| {
        Err(format!(
            "The settings export is damaged: \"{key}\" is not readable."
        ))
    };
    for key in ["projects", "layouts"] {
        if let Some(value) = data.get(key) {
            if !value
                .as_array()
                .is_some_and(|l| l.iter().all(Value::is_object))
            {
                return damaged(key);
            }
        }
    }
    for key in [
        "highlights",
        "keybindings",
        "appearance",
        "accounts",
        "homeLayout",
        "sidePanel",
    ] {
        if data.get(key).is_some_and(|value| !value.is_object()) {
            return damaged(key);
        }
    }
    if data.get("savedPrompts").is_some_and(|v| !v.is_array()) {
        return damaged("savedPrompts");
    }
    if let Some(status) = data.get("agentStatus") {
        if !status
            .as_object()
            .is_some_and(|s| s.values().all(Value::is_boolean))
        {
            return damaged("agentStatus");
        }
    }
    Ok(())
}

/// Lays the file's object over the one here, key by key.
fn overlay(
    object: &mut Map<String, Value>,
    key: &str,
    value: &Value,
    takes: impl Fn(&str) -> bool,
) {
    let mut next = object
        .get(key)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (name, entry) in value.as_object().into_iter().flatten() {
        if takes(name) {
            next.insert(name.clone(), entry.clone());
        }
    }
    object.insert(key.into(), next.into());
}
