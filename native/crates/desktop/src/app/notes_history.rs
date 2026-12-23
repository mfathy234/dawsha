//! Keeping the notification list current: it is read again after every write, the toasts and status
//! messages are written into it, and each row offers what can still be done about it.

use super::clips::notice_pane;
use super::{App, HomeBoardMsg, Layout, Msg};
use crate::notify::{append_history, history_changes};
use crate::notify_history::{self, HistoryRow};
use crate::services::now_millis;
use serde_json::{json, Value};
use std::time::Instant;

/// An undo a toast offered, with the toast's words: it works only while that toast's state is still there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Live {
    Account(String),
    Home(String),
    Rewind(String),
}

impl Live {
    fn offered(&self, app: &App) -> Option<Msg> {
        match self {
            Live::Account(words) => app
                .panel
                .accounts
                .notice
                .as_ref()
                .is_some_and(|notice| notice.text == *words && notice.undo.is_some())
                .then_some(Msg::UndoAccountSwitch),
            Live::Home(words) => app
                .home
                .board
                .undo
                .as_ref()
                .is_some_and(|undo| undo.text == *words && undo.until > Instant::now())
                .then_some(Msg::HomeBoard(HomeBoardMsg::Undo)),
            Live::Rewind(words) => app
                .turns
                .rewind
                .undone
                .as_ref()
                .is_some_and(|(text, redo)| text == words && redo.is_some())
                .then_some(Msg::Turn(super::turns::TurnMsg::Rewind(
                    super::turns::RewindMsg::UndoRedo,
                ))),
        }
    }
}

/// What the row's button says and does; `None` when there is nothing left to do.
pub(crate) fn action(app: &App, row: &HistoryRow) -> Option<(&'static str, Msg)> {
    if let Some(msg) = app
        .notes
        .live
        .get(&row.id)
        .and_then(|live| live.offered(app))
    {
        return Some(("Undo", msg));
    }
    if let Some(index) = notice_pane(app, row) {
        let session = app.panes[index].snapshot.session;
        let asking = app
            .control
            .broker
            .pending()
            .iter()
            .any(|(_, ask)| ask.caller == session.0.to_string() && ask.title() == row.message);
        let opened = app
            .control
            .notice
            .as_ref()
            .is_some_and(|notice| notice.pane == session && notice.message == row.message);
        let label = if asking || opened {
            "Show"
        } else {
            "Go to session"
        };
        let msg = if matches!(app.layout, Layout::Grid | Layout::Focus | Layout::Panel) {
            Msg::Focus(index)
        } else {
            Msg::Sidebar(super::sidebar::SidebarMsg::Open(session.0))
        };
        return Some((label, msg));
    }
    let layout = match row.view.as_deref()? {
        "http" => Layout::Http,
        "services" => Layout::Services,
        "files" => Layout::Files,
        "work" => Layout::Delivery,
        "home" | "brief" => Layout::Home,
        _ => return None,
    };
    Some(("Open", Msg::SetLayout(layout)))
}

/// Reads the list again after a write; an open list counts what arrived as read, and keeps its dot.
pub(super) fn tick(app: &mut App) {
    let Some(folder) = app.notification_folder.clone() else {
        return;
    };
    let changes = history_changes();
    if app.notes.seen_changes == Some(changes) {
        return;
    }
    app.notes.seen_changes = Some(changes);
    app.notes.rows = notify_history::rows(&folder);
    if !app.notes.open {
        return;
    }
    let unread = app.notes.rows.iter().filter(|row| !row.read);
    app.notes.fresh.extend(unread.map(|row| row.id));
    if let Err(error) = notify_history::mark_read(&folder) {
        app.notes.problem = Some(error);
    }
}

/// The messages on screen before an update, to tell which ones it raised.
pub(super) struct Said {
    status: String,
    files: Option<String>,
    missions: Option<String>,
    delivery: Option<String>,
    account: Option<String>,
    home: Option<String>,
    rewind: Option<String>,
    opened: Option<String>,
}

/// `None` while the window keeps no history.
pub(super) fn said(app: &App) -> Option<Said> {
    app.notification_folder.as_ref()?;
    Some(Said {
        status: app.status.clone(),
        files: app.files.notice.clone(),
        missions: app.missions.notice.clone(),
        delivery: app.delivery.notice.clone(),
        account: account_words(app),
        home: app.home.board.undo.as_ref().map(|undo| undo.text.clone()),
        rewind: rewind_words(app),
        opened: app
            .control
            .notice
            .as_ref()
            .map(|notice| notice.message.clone()),
    })
}

fn account_words(app: &App) -> Option<String> {
    let notice = app.panel.accounts.notice.as_ref()?;
    Some(notice.text.clone())
}

fn rewind_words(app: &App) -> Option<String> {
    let (words, _) = app.turns.rewind.undone.as_ref()?;
    Some(words.clone())
}

/// Writes each message the update raised into the history. A message about work still going on is not kept.
pub(super) fn keep(app: &mut App, before: Said) {
    let Some(after) = said(app) else {
        return;
    };
    let plain = [
        (Some(before.status), Some(after.status)),
        (before.files, after.files),
        (before.missions, after.missions),
        (before.delivery, after.delivery),
    ];
    for (was, now) in plain {
        if let Some(words) = raised(was, now) {
            write(app, &words, None);
        }
    }
    if let Some(words) = raised(before.account, after.account) {
        if let Some(id) = write(app, &words, None) {
            app.notes.live.insert(id, Live::Account(words));
        }
    }
    if let Some(words) = raised(before.home, after.home) {
        if let Some(id) = write(app, &words, None) {
            app.notes.live.insert(id, Live::Home(words));
        }
    }
    if let Some(words) = raised(before.rewind, after.rewind) {
        if let Some(id) = write(app, &words, None) {
            app.notes.live.insert(id, Live::Rewind(words));
        }
    }
    if let Some(words) = raised(before.opened, after.opened) {
        let pane = app.control.notice.as_ref().map(|notice| notice.pane.0);
        write(app, &words, pane);
    }
}

fn raised(was: Option<String>, now: Option<String>) -> Option<String> {
    now.filter(|words| {
        let words = words.trim();
        !words.is_empty() && !words.ends_with('…') && !words.ends_with("...")
    })
    .filter(|words| was.as_ref() != Some(words))
}

fn write(app: &mut App, words: &str, pane: Option<u64>) -> Option<i64> {
    let kind = if words.starts_with("Could not") {
        "error"
    } else {
        "info"
    };
    add(app, |id| {
        let mut entry: Value = json!({
            "id": id,
            "message": words,
            "kind": kind,
            "source": "app",
            "at": now_millis(),
            "read": false,
        });
        if let Some(pane) = pane {
            entry["target"] = json!({"type": "pane", "paneId": pane.to_string()});
        }
        entry
    })
}

/// One entry written to the window's history; a failed write is told under the list.
pub(super) fn add(app: &mut App, entry: impl FnOnce(i64) -> Value) -> Option<i64> {
    let folder = app.notification_folder.as_ref()?;
    match append_history(folder, entry) {
        Ok(id) => Some(id),
        Err(error) => {
            app.notes.problem = Some(error);
            None
        }
    }
}
