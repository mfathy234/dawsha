//! "Finished, not seen yet" kept over a restart. Only session numbers and times are written, and a
//! session's start time goes with its number, so a later session given the same number is not marked.

use serde_json::{json, Value};
use std::path::Path;

const FILE_NAME: &str = "unseen-done.json";
const KEPT: usize = 100;

/// A finished session the person has not looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unseen {
    pub session: u64,
    /// When the session started, in milliseconds.
    pub started: u64,
    /// When it finished, in Unix seconds.
    pub since: u64,
}

/// The saved sessions; a missing or unreadable file gives none.
pub fn load(folder: &Path) -> Vec<Unseen> {
    let saved = std::fs::read(folder.join(FILE_NAME))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<Value>>(&bytes).ok())
        .unwrap_or_default();
    saved
        .iter()
        .filter_map(|entry| {
            let number = |name: &str| entry.get(name).and_then(Value::as_u64);
            Some(Unseen {
                session: number("session")?,
                started: number("started")?,
                since: number("since")?,
            })
        })
        .take(KEPT)
        .collect()
}

/// Writes the list through a temporary file.
pub fn save(folder: &Path, list: &[Unseen]) -> std::io::Result<()> {
    let entries: Vec<Value> = list
        .iter()
        .take(KEPT)
        .map(|unseen| {
            json!({
                "session": unseen.session,
                "started": unseen.started,
                "since": unseen.since,
            })
        })
        .collect();
    std::fs::create_dir_all(folder)?;
    let temp = folder.join(format!("{FILE_NAME}.tmp"));
    std::fs::write(&temp, serde_json::to_vec(&entries)?)?;
    std::fs::rename(&temp, folder.join(FILE_NAME))
}
