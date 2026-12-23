//! The list-shaped stores. What is here stays; the released entries it does not have are added.

use super::{Out, Planned, Projects};
use crate::files::{self, parse, HISTORY_FILE_MAX, JSON_MAX};
use crate::{counted, Kind};
use serde_json::{json, Map, Value};
use std::path::Path;

const SNAPSHOT_LIMIT: usize = 48;
const NOTIFICATION_LIMIT: usize = 200;
const SHELL_LIMIT: usize = 500;
const CONNECTION_LIMIT: usize = 50;

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn number(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn array(value: Option<Value>, rel: &str) -> Result<Vec<Value>, String> {
    match value {
        None => Ok(Vec::new()),
        Some(Value::Array(list)) => Ok(list),
        Some(_) => Err(format!("{rel} has a shape this version does not know.")),
    }
}

fn object(value: Option<Value>, rel: &str) -> Result<Map<String, Value>, String> {
    match value {
        None => Ok(Map::new()),
        Some(Value::Object(map)) => Ok(map),
        Some(_) => Err(format!("{rel} has a shape this version does not know.")),
    }
}

fn load(folder: &Path, rel: &str) -> Result<Option<Value>, String> {
    let max = if rel.starts_with("local-history/") {
        HISTORY_FILE_MAX
    } else {
        JSON_MAX
    };
    files::read(&folder.join(rel), max)?
        .map(|bytes| parse(&bytes, rel))
        .transpose()
}

fn save(planned: &mut Planned, rel: &str, value: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|_| format!("{rel} could not be encoded."))?;
    planned.files.push(Out {
        rel: rel.into(),
        bytes,
    });
    Ok(())
}

fn report(planned: &mut Planned, added: usize, word: &str) {
    if added > 0 {
        planned
            .lines
            .push(format!("{} added", counted(added, word)));
    }
}

/// Fills the room left under `limit` with the newest new entries; nothing here is dropped.
fn fill(
    here: &mut Vec<Value>,
    mut new: Vec<Value>,
    limit: usize,
    word: &str,
    planned: &mut Planned,
) {
    new.sort_by_key(|v| std::cmp::Reverse(number(v, "at")));
    let room = limit.saturating_sub(here.len());
    if new.len() > room {
        planned.notes.push(format!(
            "{} left out: only {limit} are kept.",
            counted(new.len() - room, word)
        ));
        new.truncate(room);
    }
    report(planned, new.len(), word);
    here.extend(new);
    here.sort_by_key(|v| std::cmp::Reverse(number(v, "at")));
}

fn remap_panes(snapshot: &mut Value, projects: &Projects) {
    let panes = snapshot
        .get_mut("workspace")
        .and_then(|w| w.get_mut("panes"))
        .and_then(Value::as_array_mut);
    for pane in panes.into_iter().flatten() {
        if let Some(id) = projects.ids.get(text(pane, "projectId")) {
            pane["projectId"] = id.clone().into();
        }
    }
}

fn snapshots(
    native: &Path,
    source: &Path,
    projects: &Projects,
    planned: &mut Planned,
) -> Result<(), String> {
    let rel = "layout-snapshots.json";
    let mut here = array(load(native, rel)?, rel)?;
    let mut file = array(load(source, rel)?, rel)?;
    file.retain(|s| {
        s.get("workspace").is_some() && here.iter().all(|h| number(h, "at") != number(s, "at"))
    });
    for snapshot in &mut file {
        remap_panes(snapshot, projects);
    }
    if file.is_empty() {
        return Ok(());
    }
    let before = here.len();
    fill(&mut here, file, SNAPSHOT_LIMIT, "snapshot", planned);
    if here.len() > before {
        save(planned, rel, &Value::Array(here))?;
    }
    Ok(())
}

fn notifications(native: &Path, source: &Path, planned: &mut Planned) -> Result<(), String> {
    let rel = "notification-history.json";
    let mut here = array(load(native, rel)?, rel)?;
    let same = |a: &Value, b: &Value| {
        number(a, "at") == number(b, "at")
            && text(a, "message") == text(b, "message")
            && text(a, "source") == text(b, "source")
    };
    let mut new = array(load(source, rel)?, rel)?;
    new.retain(|n| n.is_object() && !here.iter().any(|h| same(h, n)));
    let mut next = here.iter().map(|h| number(h, "id")).max().unwrap_or(0);
    for entry in &mut new {
        next += 1;
        entry["id"] = json!(next);
    }
    if new.is_empty() {
        return Ok(());
    }
    let before = here.len();
    fill(&mut here, new, NOTIFICATION_LIMIT, "notification", planned);
    if here.len() > before {
        save(planned, rel, &Value::Array(here))?;
    }
    Ok(())
}

fn shell_history(
    native: &Path,
    source: &Path,
    projects: &Projects,
    planned: &mut Planned,
) -> Result<(), String> {
    let rel = "shell-history.json";
    let mut here = object(load(native, rel)?, rel)?;
    let file = object(load(source, rel)?, rel)?;
    let mut added = 0;
    for (id, entries) in file {
        let key = projects.folders.get(&id).cloned().unwrap_or(id);
        let mut list = array(here.get(&key).cloned(), rel)?;
        for entry in array(Some(entries), rel)? {
            if list.len() < SHELL_LIMIT && !list.contains(&entry) {
                list.push(entry);
                added += 1;
            }
        }
        list.sort_by_key(|v| std::cmp::Reverse(number(v, "at")));
        here.insert(key, list.into());
    }
    if added > 0 {
        report(planned, added, "shell command");
        save(planned, rel, &Value::Object(here))?;
    }
    Ok(())
}

fn connections(native: &Path, source: &Path, planned: &mut Planned) -> Result<(), String> {
    let rel = "db-connections.json";
    let mut root = object(load(native, rel)?, rel)?;
    let mut here = array(root.get("connections").cloned(), rel)?;
    let file = object(load(source, rel)?, rel)?;
    let mut added = 0;
    let mut again = Vec::new();
    for mut record in array(file.get("connections").cloned(), rel)? {
        let (id, name) = (
            text(&record, "id").to_string(),
            text(&record, "name").to_string(),
        );
        if id.is_empty() || name.is_empty() {
            continue;
        }
        if let Some(old) = here.iter().find(|h| text(h, "id") == id) {
            let mut public = record.clone();
            if let Some(map) = public.as_object_mut() {
                map.remove("secret");
            }
            let mut mine = old.clone();
            if let Some(map) = mine.as_object_mut() {
                map.remove("secret");
            }
            if mine != public {
                planned
                    .notes
                    .push(format!("Connection {name}: the one here was kept."));
            }
            continue;
        }
        if here.len() >= CONNECTION_LIMIT {
            planned.notes.push(format!(
                "Connection {name} left out: {CONNECTION_LIMIT} are kept."
            ));
            continue;
        }
        let taken = |n: &str| here.iter().any(|h| text(h, "name").eq_ignore_ascii_case(n));
        let mut unique = name.clone();
        while taken(&unique) {
            unique.push_str(" (from Dawsha)");
        }
        let Some(map) = record.as_object_mut() else {
            continue;
        };
        if map.remove("secret").is_some() {
            again.push(unique.clone());
        }
        map.insert("name".into(), unique.into());
        here.push(record);
        added += 1;
    }
    if !again.is_empty() {
        planned.notes.push(format!(
            "Enter the password again for: {}.",
            again.join(", ")
        ));
    }
    if added > 0 {
        report(planned, added, "database connection");
        root.insert("version".into(), json!(1));
        root.insert("connections".into(), here.into());
        save(planned, rel, &Value::Object(root))?;
    }
    Ok(())
}

fn breakpoints(native: &Path, source: &Path, planned: &mut Planned) -> Result<(), String> {
    let rel = "debug-breakpoints.json";
    let mut root = object(load(native, rel)?, rel)?;
    let mut here = object(root.get("projects").cloned(), rel)?;
    let file = object(load(source, rel)?, rel)?;
    let mut added = 0;
    for (folder, entry) in object(file.get("projects").cloned(), rel)? {
        let Some(mine) = here.get_mut(&folder) else {
            added += 1;
            here.insert(folder, entry);
            continue;
        };
        let mut files = object(mine.get("files").cloned(), rel)?;
        let before = files.len();
        for (path, points) in object(entry.get("files").cloned(), rel)? {
            files.entry(path).or_insert(points);
        }
        if files.len() > before {
            added += 1;
            mine["files"] = Value::Object(files);
        }
    }
    if added > 0 {
        report(planned, added, "breakpoint list");
        root.insert("projects".into(), here.into());
        save(planned, rel, &Value::Object(root))?;
    }
    let rel = "debug-selected.json";
    let mut selected = object(load(native, rel)?, rel)?;
    let before = selected.len();
    for (folder, id) in object(load(source, rel)?, rel)? {
        selected.entry(folder).or_insert(id);
    }
    if selected.len() > before {
        save(planned, rel, &Value::Object(selected))?;
    }
    Ok(())
}

fn file_versions(native: &Path, source: &Path, planned: &mut Planned) -> Result<(), String> {
    let (mut added, mut damaged) = (0, 0);
    for (rel, _) in super::source_files(source, Kind::FileVersions) {
        let merged = (|| {
            let mut here = array(
                load(native, &rel)?.and_then(|v| v.get("entries").cloned()),
                &rel,
            )?;
            let file = load(source, &rel)?.and_then(|v| v.get("entries").cloned());
            let before = here.len();
            for entry in array(file, &rel)? {
                if here.iter().all(|h| text(h, "id") != text(&entry, "id")) {
                    here.push(entry);
                }
            }
            here.sort_by_key(|v| number(v, "at"));
            Ok::<_, String>((here.len() > before).then_some(here))
        })();
        match merged {
            Ok(Some(entries)) => {
                save(planned, &rel, &json!({ "entries": entries }))?;
                added += 1;
            }
            Ok(None) => {}
            Err(_) => damaged += 1,
        }
    }
    report(planned, added, "file history");
    if damaged > 0 {
        planned.notes.push(format!(
            "{} damaged and skipped.",
            counted(damaged, "file history")
        ));
    }
    Ok(())
}

pub(super) fn plan(
    native: &Path,
    source: &Path,
    kind: Kind,
    projects: &Projects,
    planned: &mut Planned,
) -> Result<(), String> {
    match kind {
        Kind::Snapshots => snapshots(native, source, projects, planned),
        Kind::Notifications => notifications(native, source, planned),
        Kind::ShellHistory => shell_history(native, source, projects, planned),
        Kind::Connections => connections(native, source, planned),
        Kind::Breakpoints => breakpoints(native, source, planned),
        Kind::FileVersions => file_versions(native, source, planned),
        _ => Ok(()),
    }
}
