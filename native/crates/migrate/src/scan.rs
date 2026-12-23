//! What the released profile holds: counts per store, what is damaged, and what cannot come and why.

use crate::files::{self, parse, read, JSON_MAX};
use crate::plan::{missions, source_files};
use crate::{counted, Kind};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// The newest settings file version this build understands.
const SETTINGS_VERSION: u64 = 2;

/// One store that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    pub count: usize,
    /// Why this store is skipped, when it cannot be brought.
    pub skipped: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scan {
    pub source: PathBuf,
    /// The released app seems to be open, so copied files may be a moment old.
    pub running: bool,
    pub items: Vec<Item>,
    /// What does not come over, each with its reason.
    pub cannot: Vec<String>,
}

impl Scan {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Reads the released settings, refusing a damaged or newer file.
pub(crate) fn settings(bytes: &[u8]) -> Result<Map<String, Value>, String> {
    let Value::Object(object) = parse(bytes, "settings.json")? else {
        return Err("settings.json is damaged.".into());
    };
    if object
        .get("version")
        .and_then(Value::as_u64)
        .is_some_and(|version| version > SETTINGS_VERSION)
    {
        return Err("settings.json was written by a newer Dawsha.".into());
    }
    Ok(object)
}

fn length(object: &Map<String, Value>, key: &str) -> usize {
    object
        .get(key)
        .and_then(Value::as_array)
        .map_or(0, Vec::len)
}

fn settings_count(object: &Map<String, Value>, kind: Kind) -> usize {
    match kind {
        Kind::Projects => length(object, "projects"),
        Kind::Prompts => length(object, "savedPrompts"),
        Kind::Schedules => length(object, "scheduledRuns") + length(object, "queuedPrompts"),
        _ => object.len(),
    }
}

/// How many things a copied file of one store holds.
fn count(kind: Kind, rel: &str, bytes: &[u8]) -> Result<usize, String> {
    let value = parse(bytes, rel)?;
    let newer = |max: u64| {
        if value
            .get("version")
            .and_then(Value::as_u64)
            .is_some_and(|v| v > max)
        {
            Err(format!("{rel} was written by a newer Dawsha."))
        } else {
            Ok(())
        }
    };
    let wrong = || format!("{rel} has a shape this version does not know.");
    let list = |value: Option<&Value>| value.and_then(Value::as_array).map(Vec::len);
    match kind {
        Kind::Snapshots | Kind::Notifications => list(Some(&value)).ok_or_else(wrong),
        Kind::Connections => {
            newer(1)?;
            list(value.get("connections")).ok_or_else(wrong)
        }
        Kind::ShellHistory => {
            let projects = value.as_object().ok_or_else(wrong)?;
            Ok(projects.values().filter_map(|v| list(Some(v))).sum())
        }
        Kind::Breakpoints => value
            .get("projects")
            .and_then(Value::as_object)
            .map(Map::len)
            .ok_or_else(wrong),
        Kind::FileVersions => list(value.get("entries")).map(|_| 1).ok_or_else(wrong),
        _ => Ok(0),
    }
}

/// Looks at the released profile without writing, locking or renaming anything in it.
pub fn scan(source: &Path) -> Result<Scan, String> {
    if !dawsha_core::local_path::is_local(source) {
        return Err("The Dawsha data folder is on a network drive, so it is not read.".into());
    }
    let mut found = Scan {
        source: source.to_path_buf(),
        running: source.join("lockfile").exists(),
        ..Scan::default()
    };
    if !source.is_dir() {
        return Ok(found);
    }
    let settings_file = read(&source.join("settings.json"), JSON_MAX)
        .and_then(|bytes| bytes.map(|bytes| settings(&bytes)).transpose());
    match &settings_file {
        Ok(Some(object)) => {
            for kind in Kind::ALL.into_iter().filter(|k| k.in_settings()) {
                let count = settings_count(object, kind);
                if count > 0 {
                    found.items.push(Item {
                        kind,
                        count,
                        skipped: None,
                    });
                }
            }
        }
        Ok(None) => {}
        Err(why) => found.items.push(Item {
            kind: Kind::Preferences,
            count: 0,
            skipped: Some(format!(
                "{why} Projects, prompts, preferences and schedules are skipped."
            )),
        }),
    }
    for kind in Kind::ALL.into_iter().filter(|k| !k.in_settings()) {
        let mut total = 0;
        let mut skipped = None;
        for (rel, max) in source_files(source, kind) {
            let counted = read(&source.join(&rel), max).and_then(|bytes| match bytes {
                None => Ok(0),
                Some(_) if rel.ends_with("-wal") || rel.ends_with("-journal") => Ok(0),
                Some(_) if rel == "debug-selected.json" => Ok(0),
                Some(_) if kind == Kind::Missions => missions::count(source),
                Some(bytes) => count(kind, &rel, &bytes),
            });
            match counted {
                Ok(n) => total += n,
                Err(why) => skipped = Some(why),
            }
        }
        if total > 0 || skipped.is_some() {
            found.items.push(Item {
                kind,
                count: total,
                skipped: skipped.filter(|_| total == 0),
            });
        }
    }
    found.cannot = cannot(source, settings_file.ok().flatten().as_ref());
    Ok(found)
}

fn files_in(folder: &Path) -> usize {
    files::entries(folder)
        .iter()
        .filter(|(_, dir)| !dir)
        .count()
}

fn has(source: &Path, rel: &str) -> bool {
    source.join(rel).exists()
}

fn cannot(source: &Path, settings: Option<&Map<String, Value>>) -> Vec<String> {
    let mut lines = Vec::new();
    let tokens = files_in(&source.join("devops-tokens"));
    if tokens > 0 {
        lines.push(format!(
            "{}: encrypted by Dawsha. Enter them again in Settings > Accounts.",
            counted(tokens, "DevOps token")
        ));
    }
    let keys = read(&source.join("crypto-keys.json"), JSON_MAX)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let names: Vec<&str> = keys
        .as_ref()
        .and_then(|v| v.get("keys")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(|key| key.get("name")?.as_str())
        .collect();
    if !names.is_empty() {
        lines.push(format!(
            "Saved encryption keys: encrypted by Dawsha. Enter again: {}.",
            names.join(", ")
        ));
    }
    for (rel, line) in [
        ("db-saved-queries.json", "Saved database queries: encrypted by Dawsha."),
        ("db-query-history.json", "Database query history: encrypted by Dawsha."),
        ("clipboard-history.bin", "Clipboard history: encrypted by Dawsha."),
        (
            "http",
            "HTTP history, open tabs, cookies and local variable values: encrypted by Dawsha. Collections and shared environments are already shared.",
        ),
        (
            "Local Storage",
            "Chat input history, reviewed comment marks, board filters and recent commands: kept inside Dawsha's browser storage.",
        ),
        ("debug-trust.json", "Trusted run configurations: approve them again here."),
        ("remote-devices.json", "Paired remote devices: pair them again here."),
    ] {
        if has(source, rel) {
            lines.push(line.into());
        }
    }
    if settings.is_some_and(|s| length(s, "relays") > 0) {
        lines.push("Relay chats: this version has no place for them yet.".into());
    }
    if settings.is_some() {
        lines.push(
            "Full access, agent control, remote access, startup, presets, run commands, checks and program paths: never brought over. Turn them on here yourself.".into(),
        );
    }
    lines
}
