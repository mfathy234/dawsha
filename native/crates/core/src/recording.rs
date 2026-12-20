//! One recording as the supervisor reports it to a window: the sidecar fields the list shows, plus its size.

use crate::wire::{Reader, WireError, Writer};

/// A recording in the recordings folder, as listed for a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingEntry {
    /// The recording id, `YYYY-MM-DD/<name>`.
    pub id: String,
    /// The title shown in the list.
    pub title: String,
    /// The project the session belongs to; empty when none.
    pub project_name: String,
    /// The agent in the tab: `claude`, `codex`, `agy` or `shell`.
    pub agent: String,
    /// The working folder at start.
    pub cwd: String,
    /// Start time in milliseconds since the Unix epoch.
    pub started_at: i64,
    /// End time in milliseconds since the Unix epoch; `None` while the session is still recording.
    pub ended_at: Option<i64>,
    /// Size of the `.cast` file in bytes.
    pub bytes: u64,
    /// Whether the supervisor is still writing this recording.
    pub live: bool,
}

pub(crate) fn write_entry(w: &mut Writer, e: &RecordingEntry) {
    w.str(&e.id);
    w.str(&e.title);
    w.str(&e.project_name);
    w.str(&e.agent);
    w.str(&e.cwd);
    w.u64(u64::from_be_bytes(e.started_at.to_be_bytes()));
    match e.ended_at {
        Some(at) => {
            w.bool(true);
            w.u64(u64::from_be_bytes(at.to_be_bytes()));
        }
        None => w.bool(false),
    }
    w.u64(e.bytes);
    w.bool(e.live);
}

pub(crate) fn read_entry(r: &mut Reader) -> Result<RecordingEntry, WireError> {
    let id = r.str()?.to_string();
    let title = r.str()?.to_string();
    let project_name = r.str()?.to_string();
    let agent = r.str()?.to_string();
    let cwd = r.str()?.to_string();
    let started_at = i64::from_be_bytes(r.u64()?.to_be_bytes());
    let ended_at = if r.bool()? {
        Some(i64::from_be_bytes(r.u64()?.to_be_bytes()))
    } else {
        None
    };
    let bytes = r.u64()?;
    let live = r.bool()?;
    Ok(RecordingEntry {
        id,
        title,
        project_name,
        agent,
        cwd,
        started_at,
        ended_at,
        bytes,
        live,
    })
}
