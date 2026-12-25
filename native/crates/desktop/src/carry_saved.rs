//! The limits already dealt with, kept over a restart, so a cancelled one stays cancelled. Only conversation ids and
//! reset times are written.

use std::collections::HashMap;
use std::path::Path;

const FILE_NAME: &str = "limits-handled.json";

/// Each conversation with the reset it was last dealt with for; a missing or unreadable file gives none.
pub fn load(folder: &Path) -> HashMap<String, i64> {
    std::fs::read(folder.join(FILE_NAME))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Writes the resets still to come through a temporary file.
pub fn save(folder: &Path, handled: &HashMap<String, i64>, now_ms: i64) -> std::io::Result<()> {
    let ahead: HashMap<&String, &i64> = handled.iter().filter(|(_, at)| **at > now_ms).collect();
    std::fs::create_dir_all(folder)?;
    let temp = folder.join(format!("{FILE_NAME}.tmp"));
    std::fs::write(&temp, serde_json::to_vec(&ahead)?)?;
    std::fs::rename(&temp, folder.join(FILE_NAME))
}
