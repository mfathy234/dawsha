//! Sessions that need the user: when a pane starts waiting, the toast text, the once-per-prompt rule, and the
//! notification history Dawsha 1 keeps in its user-data folder.

use dawsha_core::ids::SessionId;
use dawsha_status::prompt::{parse_permission_detail, whole_command};
use dawsha_system::{
    load_notifications, notify_text, save_notifications, NotificationText, PermissionDetail,
};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// What one pane's waiting state asks for in this scan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NeedsEvents {
    /// The pane just started waiting, so the history gets a line for it.
    pub record: bool,
    /// The pane is waiting, the window is in the background and this prompt has not been announced yet.
    pub toast: bool,
}

/// Remembers which panes were waiting at the last scan, and which prompts were already announced.
#[derive(Debug, Default)]
pub struct NeedsWatch {
    waiting: HashSet<SessionId>,
    announced: HashSet<SessionId>,
}

/// Remembers agent turns that the window saw working, so a settled idle screen can be announced once.
#[derive(Debug, Default)]
pub struct DoneWatch {
    sessions: HashMap<SessionId, DoneMemory>,
}

#[derive(Debug, Default)]
struct DoneMemory {
    working: bool,
    idle_scans: u8,
}

impl DoneWatch {
    /// Reports whether one pane finished a previously observed turn after two idle scans.
    pub fn observe(&mut self, session: SessionId, working: bool, blocked: bool) -> bool {
        let memory = self.sessions.entry(session).or_default();
        if working {
            memory.working = true;
            memory.idle_scans = 0;
            return false;
        }
        if blocked {
            memory.working = false;
            memory.idle_scans = 0;
            return false;
        }
        if !memory.working {
            memory.idle_scans = 0;
            return false;
        }
        memory.idle_scans = memory.idle_scans.saturating_add(1);
        if memory.idle_scans < 2 {
            return false;
        }
        memory.working = false;
        memory.idle_scans = 0;
        true
    }

    /// Forgets sessions that are no longer open.
    pub fn retain(&mut self, open: &[SessionId]) {
        self.sessions.retain(|session, _| open.contains(session));
    }
}

impl NeedsWatch {
    /// An empty watch: no pane is waiting and nothing was announced.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reports one pane for this scan. `window_focused` is whether the window has focus, and `pane_focused` whether the
    /// pane is the one the user is in. A prompt is announced once; the user looking at the pane again re-arms it.
    pub fn observe(
        &mut self,
        session: SessionId,
        waiting: bool,
        window_focused: bool,
        pane_focused: bool,
    ) -> NeedsEvents {
        if !waiting {
            self.waiting.remove(&session);
            self.announced.remove(&session);
            return NeedsEvents::default();
        }
        let record = self.waiting.insert(session);
        if window_focused && pane_focused {
            self.announced.remove(&session);
            return NeedsEvents {
                record,
                toast: false,
            };
        }
        let toast = !window_focused && self.announced.insert(session);
        NeedsEvents { record, toast }
    }

    /// Forgets the panes that are no longer open.
    pub fn retain(&mut self, open: &[SessionId]) {
        self.waiting.retain(|session| open.contains(session));
        self.announced.retain(|session| open.contains(session));
    }
}

/// The toast for a pane that needs the user: its title, what it asks for, and the project and agent line.
pub fn needs_text(title: &str, project: Option<&str>, agent: &str, tail: &str) -> NotificationText {
    let detail = match whole_command(tail) {
        Some(command) => Some(PermissionDetail {
            tool: "Bash".to_string(),
            target: command,
        }),
        None => {
            let parsed = parse_permission_detail(tail);
            (!parsed.target.is_empty()).then_some(PermissionDetail {
                tool: parsed.tool,
                target: parsed.target,
            })
        }
    };
    notify_text(title, true, project, agent, detail.as_ref(), None)
}

/// The history line for a pane that started waiting, in the Dawsha 1 format (`kind` and `source` are `needs`).
pub fn needs_entry(
    id: i64,
    title: &str,
    project: Option<&str>,
    session: SessionId,
    at: i64,
) -> Value {
    let message = match project.filter(|name| !name.is_empty()) {
        Some(name) => format!("{title} in {name} needs you"),
        None => format!("{title} needs you"),
    };
    let mut entry = json!({
        "id": id,
        "message": message,
        "kind": "needs",
        "source": "needs",
        "at": at,
        "read": false,
        "target": {"type": "pane", "paneId": session.0.to_string()}
    });
    if let Some(name) = project.filter(|name| !name.is_empty()) {
        entry["group"] = json!(name);
    }
    entry
}

/// The history keeps at most this much of a message.
const MAX_KEPT_MESSAGE: usize = 500;
/// One writer of the history at a time: every write loads the list, changes it and saves it.
static HISTORY: Mutex<()> = Mutex::new(());
static HISTORY_CHANGES: AtomicU64 = AtomicU64::new(0);

/// How many times this window has written the history.
pub fn history_changes() -> u64 {
    HISTORY_CHANGES.load(Ordering::Relaxed)
}

/// Runs a change of the saved history alone, then tells the list it changed.
pub fn change_history<T>(change: impl FnOnce() -> T) -> T {
    let _alone = HISTORY.lock().unwrap_or_else(PoisonError::into_inner);
    let done = change();
    HISTORY_CHANGES.fetch_add(1, Ordering::Relaxed);
    done
}

/// Adds one entry at the top of the saved history, with secrets masked, and answers its id: one more than the
/// largest saved id. An equal message kept earlier goes, so it is listed once, at its newest time.
pub fn append_history(folder: &Path, entry_at: impl FnOnce(i64) -> Value) -> Result<i64, String> {
    change_history(|| append(folder, entry_at))
}

fn append(folder: &Path, entry_at: impl FnOnce(i64) -> Value) -> Result<i64, String> {
    let mut list = load_notifications(folder);
    let next = list
        .iter()
        .filter_map(|item| item.get("id").and_then(Value::as_i64))
        .max()
        .unwrap_or(0)
        + 1;
    let mut entry = entry_at(next);
    if let Some(message) = entry.get("message").and_then(Value::as_str) {
        let kept: String = crate::ask_mask::mask_secrets(message)
            .chars()
            .take(MAX_KEPT_MESSAGE)
            .collect();
        entry["message"] = json!(kept);
    }
    // Read back the way it is saved, so an empty group or a missing source still counts as the same message.
    let Some(entry) = dawsha_system::sanitize_notifications(&json!([entry])).pop() else {
        return Err("The notification has no message to keep.".to_string());
    };
    let same = |old: &Value| {
        ["message", "source", "group", "target"]
            .iter()
            .all(|field| old.get(field) == entry.get(field))
    };
    list.retain(|old| !same(old));
    let mut entries = vec![entry];
    entries.append(&mut list);
    save_notifications(folder, &Value::Array(entries))?;
    Ok(next)
}

/// The Dawsha 1 user-data folder: `DAWSHA_USER_DATA` when set, otherwise `Dawsha` under `%APPDATA%`.
pub fn user_data_dir(env: impl Fn(&str) -> Option<String>) -> PathBuf {
    if let Some(dir) = env("DAWSHA_USER_DATA").filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir);
    }
    let roaming = env("APPDATA")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir(&env).join("AppData").join("Roaming"));
    roaming.join("Dawsha")
}

/// The user's home folder: `USERPROFILE`, falling back to `HOME`, then the current folder.
pub fn home_dir(env: impl Fn(&str) -> Option<String>) -> PathBuf {
    env("USERPROFILE")
        .or_else(|| env("HOME"))
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
}
