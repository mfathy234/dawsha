//! Claude Code's task list: one small file per task, in a folder named after the session. The files
//! always hold the whole list, also when the calls that made it are far back in a long log.

use crate::inventory::{clean_label, InventoryStep};
use serde_json::Value;
use std::fs;
use std::path::Path;

/// The most tasks read for one session.
const TASKS_MAX: usize = 500;
/// A task file larger than this is not read.
const TASK_BYTES: u64 = 256 * 1024;

/// The session's tasks in the order they were made; empty when it keeps none. `projects` is Claude
/// Code's `projects` folder, which the `tasks` folder sits beside.
pub fn read(projects: &Path, session_id: &str) -> Vec<InventoryStep> {
    let plain = !session_id.is_empty()
        && session_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
    let Some(home) = projects.parent().filter(|_| plain) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(home.join("tasks").join(session_id)) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let number = name.to_str()?.strip_suffix(".json")?.parse::<u64>().ok()?;
            Some((number, entry.path()))
        })
        .collect();
    files.sort_unstable_by_key(|(number, _)| *number);
    let skipped = files.len().saturating_sub(TASKS_MAX);
    files
        .iter()
        .skip(skipped)
        .filter_map(|(_, path)| step(path))
        .collect()
}

fn step(path: &Path) -> Option<InventoryStep> {
    let small = fs::metadata(path).is_ok_and(|data| data.is_file() && data.len() <= TASK_BYTES);
    // A file being written right now is read whole the next time.
    let task: Value =
        serde_json::from_str(&fs::read_to_string(path).ok().filter(|_| small)?).ok()?;
    let text = |key: &str| {
        let words = clean_label(task.get(key)?.as_str()?);
        (!words.is_empty()).then_some(words)
    };
    let status = match task.get("status").and_then(Value::as_str) {
        Some("deleted") => return None,
        Some(status @ ("completed" | "in_progress")) => status,
        _ => "pending",
    };
    Some(InventoryStep {
        label: text("subject")?,
        status: status.to_owned(),
        active: text("activeForm"),
    })
}
