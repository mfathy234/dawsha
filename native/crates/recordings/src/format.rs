//! Recording ids, file names and the `.json` sidecar, in the same shape the Electron app writes.

use serde_json::{json, Value};
use std::io;
use std::path::Path;
use time::{OffsetDateTime, UtcOffset};

pub const DAY_MS: i64 = 86_400_000;
pub const MEGABYTE: u64 = 1024 * 1024;
pub const MAX_RECORDING_BYTES: u64 = 32 * MEGABYTE;
pub const MAX_READ_BYTES: u64 = MAX_RECORDING_BYTES + MEGABYTE;
pub const MAX_TITLE_CHARS: usize = 200;
const MAX_NAME_LEN: usize = 120;
const MAX_FILE_NAME_CHARS: usize = 80;
const AGENTS: [&str; 4] = ["claude", "codex", "agy", "shell"];

/// Atomically replaces one recording sidecar with the supplied complete metadata JSON.
pub fn write_meta_atomic(path: &Path, contents: &str) -> io::Result<()> {
    let mut name = path
        .file_name()
        .ok_or_else(|| io::Error::other("The recording details path has no file name."))?
        .to_os_string();
    name.push(".tmp");
    let temporary = path.with_file_name(name);
    std::fs::write(&temporary, contents)?;
    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

/// True for a `YYYY-MM-DD` folder name.
pub fn is_day_folder(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
}

/// True for an id of the form `YYYY-MM-DD/name` that cannot leave the recordings folder.
pub fn is_recording_id(id: &str) -> bool {
    let Some((day, name)) = id.split_once('/') else {
        return false;
    };
    is_day_folder(day)
        && (1..=MAX_NAME_LEN).contains(&name.len())
        && name.bytes().all(is_name_byte)
        && !id.contains("..")
}

fn is_name_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-')
}

/// Makes a terminal id safe for a file name: other characters become `_`, at most 80 long.
pub fn safe_file_name(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| {
            if u8::try_from(c).is_ok_and(is_name_byte) {
                c
            } else {
                '_'
            }
        })
        .take(MAX_FILE_NAME_CHARS)
        .collect();
    if cleaned.is_empty() {
        "terminal".into()
    } else {
        cleaned
    }
}

/// The local-time day folder for a wall-clock time in milliseconds.
pub fn date_folder(ms: i64) -> String {
    let Ok(utc) = OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000) else {
        return "1970-01-01".into();
    };
    let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
    let day = utc.to_offset(offset).date();
    format!(
        "{:04}-{:02}-{:02}",
        day.year(),
        u8::from(day.month()),
        day.day()
    )
}

/// Lower-case base-36 text, as JavaScript's `toString(36)` writes it.
pub fn to_base36(value: i64) -> String {
    let mut rest = value.max(0);
    let mut digits = Vec::new();
    loop {
        let digit = u32::try_from(rest % 36).unwrap_or(0);
        digits.push(char::from_digit(digit, 36).unwrap_or('0'));
        rest /= 36;
        if rest == 0 {
            break;
        }
    }
    digits.iter().rev().collect()
}

/// The id for a recording of `terminal_id` started at `started_at` (wall-clock ms).
pub fn recording_id(terminal_id: &str, started_at: i64) -> String {
    format!(
        "{}/{}-{}",
        date_folder(started_at),
        safe_file_name(terminal_id),
        to_base36(started_at)
    )
}

/// What the `.json` sidecar says about one recording.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordingMeta {
    /// Day folder and file name, e.g. `2026-10-15/term-1a2b`.
    pub id: String,
    /// The terminal the recording belongs to.
    pub terminal_id: String,
    /// Project the terminal belonged to, when known.
    pub project_id: Option<String>,
    /// Project name shown in the list.
    pub project_name: String,
    /// Agent in the tab: `claude`, `codex`, `agy` or `shell`.
    pub agent: String,
    /// Pane title, editable after the fact.
    pub title: String,
    /// Working folder when recording started.
    pub cwd: String,
    /// Wall-clock start in milliseconds.
    pub started_at: i64,
    /// Wall-clock end in milliseconds; `None` while live.
    pub ended_at: Option<i64>,
    /// Exit code of the process, when it ended with one.
    pub exit_code: Option<i64>,
    /// `size-limit` when the recording stopped at the size cap.
    pub end_reason: Option<String>,
    /// Terminal width in cells at start.
    pub cols: u32,
    /// Terminal height in cells at start.
    pub rows: u32,
}

impl RecordingMeta {
    /// The sidecar text, with the same keys the Electron app writes.
    pub fn to_json(&self) -> String {
        json!({
            "id": self.id,
            "terminalId": self.terminal_id,
            "projectId": self.project_id,
            "projectName": self.project_name,
            "agent": self.agent,
            "title": self.title,
            "cwd": self.cwd,
            "startedAt": self.started_at,
            "endedAt": self.ended_at,
            "exitCode": self.exit_code,
            "endReason": self.end_reason,
            "cols": self.cols,
            "rows": self.rows,
        })
        .to_string()
    }

    /// Reads a sidecar leniently, the way the Electron app does. `None` when it has no terminal or start time.
    pub fn from_json(text: &str, id: &str) -> Option<Self> {
        let raw: Value = serde_json::from_str(text).ok()?;
        let terminal_id = raw.get("terminalId")?.as_str()?.to_string();
        let started_at = raw.get("startedAt")?.as_i64()?;
        let text_of = |key: &str| {
            raw.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let size_of = |key: &str, fallback: u32| {
            raw.get(key)
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(fallback)
        };
        let agent = raw.get("agent").and_then(Value::as_str).unwrap_or("");
        Some(Self {
            id: id.to_string(),
            terminal_id,
            project_id: raw
                .get("projectId")
                .and_then(Value::as_str)
                .map(str::to_string),
            project_name: text_of("projectName"),
            agent: if AGENTS.contains(&agent) {
                agent.to_string()
            } else {
                "shell".into()
            },
            title: text_of("title"),
            cwd: text_of("cwd"),
            started_at,
            ended_at: raw.get("endedAt").and_then(Value::as_i64),
            exit_code: raw.get("exitCode").and_then(Value::as_i64),
            end_reason: (raw.get("endReason").and_then(Value::as_str) == Some("size-limit"))
                .then(|| "size-limit".to_string()),
            cols: size_of("cols", 80),
            rows: size_of("rows", 24),
        })
    }
}
