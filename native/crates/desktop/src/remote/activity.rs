//! What paired phones did, for the list in Settings.

use super::*;
use crate::app::App;
use crate::system_words::THIS_PC;

const MAX_ENTRIES: usize = 50;
const SAME_AGAIN_MS: u64 = 10_000;

/// One thing a paired device did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityEntry {
    /// When, in Unix milliseconds.
    pub at: u64,
    /// The device's name.
    pub device: String,
    /// What it did.
    pub activity: Activity,
    /// The session or prompt it acted on.
    pub detail: Option<String>,
}

/// The entry as one sentence, in Dawsha 1's words.
pub fn describe(entry: &ActivityEntry) -> String {
    let device = &entry.device;
    let detail = entry.detail.as_deref();
    let within = detail.map_or_else(String::new, |detail| format!(" in {detail}"));
    match entry.activity {
        Activity::Paired => format!("{device} paired with {THIS_PC}"),
        Activity::Approved => format!("{device} allowed {}", detail.unwrap_or("a prompt")),
        Activity::Denied => format!("{device} denied {}", detail.unwrap_or("a prompt")),
        Activity::Message => format!("{device} sent a message{within}"),
        Activity::Interrupt => format!("{device} interrupted a session{within}"),
        Activity::SessionStarted => format!("{device} started a session{within}"),
        Activity::SessionStopped => format!("{device} stopped a session{within}"),
        Activity::Blocked => format!("{device} was blocked{within}"),
    }
}

pub(super) fn record(app: &mut App, activity: Activity, device: String, session: Option<&str>) {
    let detail = if matches!(activity, Activity::Approved | Activity::Denied) {
        app.remote_approval_history
            .first()
            .and_then(|entry| entry["summary"].as_str())
            .map(str::to_owned)
    } else {
        session
            .and_then(|id| id.parse::<dawsha_core::ids::SessionId>().ok())
            .and_then(|id| app.panes.iter().find(|pane| pane.snapshot.session == id))
            .map(|pane| pane.name.clone())
    };
    if activity == Activity::Paired {
        // The code has been used; a new one is made only when asked for.
        app.remote_pairing = None;
    }
    let at = approval::now_ms();
    let same = app.remote_activity.first().is_some_and(|last| {
        last.device == device
            && last.activity == activity
            && last.detail == detail
            && at.saturating_sub(last.at) < SAME_AGAIN_MS
    });
    if same {
        return;
    }
    let entry = ActivityEntry {
        at,
        device,
        activity,
        detail,
    };
    app.remote_activity.insert(0, entry);
    app.remote_activity.truncate(MAX_ENTRIES);
}
