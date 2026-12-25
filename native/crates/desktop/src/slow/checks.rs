//! How long each check took, noted when a run ends, in a small file that keeps only the newest runs.

use serde_json::{json, Value};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The file is cut to its newer half past this.
const FILE_BYTES: u64 = 256 * 1024;

/// One finished check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub at: i64,
    /// The project's folder.
    pub folder: String,
    /// The run configuration's name, never its command line.
    pub name: String,
    pub ms: u64,
}

pub fn file_in(data: &Path) -> PathBuf {
    data.join("check-times.jsonl")
}

pub fn note(file: &Path, ran: &[Ran]) -> io::Result<()> {
    if fs::metadata(file).is_ok_and(|held| held.len() > FILE_BYTES) {
        let text = fs::read_to_string(file)?;
        let lines: Vec<&str> = text.lines().collect();
        let newer = lines.get(lines.len() / 2..).unwrap_or_default().join("\n");
        dawsha_store::write_atomic(file, format!("{newer}\n").as_bytes())?;
    }
    let mut out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    for one in ran {
        let line = json!({"at": one.at, "folder": one.folder, "name": one.name, "ms": one.ms});
        writeln!(out, "{line}")?;
    }
    Ok(())
}

pub fn since(file: &Path, since: i64) -> Vec<Ran> {
    let Ok(text) = fs::read_to_string(file) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let record: Value = serde_json::from_str(line).ok()?;
            Some(Ran {
                at: record["at"].as_i64()?,
                folder: record["folder"].as_str()?.to_string(),
                name: record["name"].as_str()?.to_string(),
                ms: record["ms"].as_u64()?,
            })
        })
        .filter(|ran| ran.at >= since)
        .collect()
}
