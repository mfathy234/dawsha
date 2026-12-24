//! The Clipboard history panel and the Notifications list: what they show, the copy, paste and delete
//! of a clip, and the confirmed clears. Copies made inside the window are recorded here.

use super::notes_history::Live;
use super::{App, Msg};
use crate::clipboard_history::{clip_name, ClipboardHistory, ClipboardSink};
use crate::notify_history::{self, HistoryRow};
use crate::services::now_millis;
use dawsha_supervisor::paths::data_dir;
use iced::Task;
use std::collections::{BTreeMap, HashSet};

/// How many clips the panel lists before the person searches.
pub const PANEL_ROWS: usize = 50;

/// A confirmation the Clipboard panel is waiting for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipAsk {
    /// Delete one clip, named by its first line.
    Delete { id: String, name: String },
    /// Clear the unpinned clips; the count is shown on the button.
    Clear { count: usize },
}

#[derive(Debug, Default)]
pub struct ClipsState {
    pub open: bool,
    /// Loaded on first use, so the file is read only when the history is needed.
    pub history: Option<ClipboardHistory>,
    pub query: String,
    pub pinned_only: bool,
    pub ask: Option<ClipAsk>,
}

#[derive(Debug, Default)]
pub struct NotesState {
    pub open: bool,
    pub unread_only: bool,
    /// The source the list is filtered to; `None` shows every source.
    pub source: Option<String>,
    pub rows: Vec<HistoryRow>,
    /// Ids that were unread when the list was opened; they stay unread until the list closes or is marked read.
    pub fresh: HashSet<i64>,
    pub ask_clear: bool,
    /// Whether the list also builds the entries past its first page.
    pub older: bool,
    /// The undos this window's notices still offer, by notice id.
    pub live: BTreeMap<i64, Live>,
    /// The history writes the rows already show.
    pub seen_changes: Option<u64>,
    /// Why the last system notification could not be shown.
    pub problem: Option<String>,
}

/// User actions of the Clipboard history panel.
#[derive(Debug, Clone)]
pub enum ClipsMsg {
    Toggle,
    Search(String),
    Copy(String),
    Paste(String),
    TogglePin(String),
    ShowPinned(bool),
    AskDelete(String),
    AskClear,
    ConfirmAsk,
    CancelAsk,
}

/// User actions of the Notifications list.
#[derive(Debug, Clone)]
pub enum NotesMsg {
    Toggle,
    SetUnreadOnly(bool),
    SetSource(Option<String>),
    ShowOlder,
    MarkRead,
    /// Opens the session of the notice with this id.
    Jump(i64),
    AskClear,
    ConfirmClear,
    CancelClear,
}

/// Collects what a copy writes, so the window can hand it to the system clipboard as a task.
#[derive(Default)]
struct Capture(Option<String>);

impl ClipboardSink for Capture {
    fn write_text(&mut self, text: &str) {
        self.0 = Some(text.to_string());
    }
}

fn history(app: &mut App) -> &mut ClipboardHistory {
    app.clips
        .history
        .get_or_insert_with(|| ClipboardHistory::open(&data_dir()))
}

/// Writes `text` to the system clipboard and, when the setting is on, records it in the clipboard history.
pub(super) fn copied(app: &mut App, text: String) -> Task<Msg> {
    if app.settings.clipboard_history {
        let now = now_millis();
        if let Err(error) = history(app).record(true, &text, now) {
            app.status = error;
        }
    }
    iced::clipboard::write(text)
}

fn close_other_menus(app: &mut App) {
    app.show_resume = false;
    app.show_folders = false;
    app.show_new = false;
    app.show_more = false;
}

/// Opens or closes the top bar's More menu, closing any other open menu.
pub(super) fn toggle_more(app: &mut App) {
    let open = !app.show_more;
    close_other_menus(app);
    app.clips.open = false;
    app.notes.open = false;
    app.show_more = open;
}

pub(super) fn update(app: &mut App, message: ClipsMsg) -> Task<Msg> {
    match message {
        ClipsMsg::Toggle => {
            app.clips.open = !app.clips.open;
            app.clips.query.clear();
            app.clips.pinned_only = false;
            app.clips.ask = None;
            app.notes.open = false;
            if app.clips.open {
                close_other_menus(app);
                history(app);
            }
        }
        ClipsMsg::Search(query) => app.clips.query = query,
        ClipsMsg::Copy(id) => return copy_clip(app, &id),
        ClipsMsg::Paste(id) => {
            super::background::close_settings(app);
            return paste_clip(app, &id);
        }
        ClipsMsg::TogglePin(id) => {
            if let Err(error) = history(app).toggle_pin(&id) {
                app.status = error;
            }
        }
        ClipsMsg::ShowPinned(pinned) => app.clips.pinned_only = pinned,
        ClipsMsg::AskDelete(id) => {
            let name = history(app).text(&id).map(|text| clip_name(text, 40));
            app.clips.ask = name.map(|name| ClipAsk::Delete { id, name });
        }
        ClipsMsg::AskClear => {
            let count = history(app)
                .entries()
                .iter()
                .filter(|clip| !clip.pinned)
                .count();
            app.clips.ask = (count > 0).then_some(ClipAsk::Clear { count });
        }
        ClipsMsg::ConfirmAsk => confirm_ask(app),
        ClipsMsg::CancelAsk => app.clips.ask = None,
    }
    Task::none()
}

fn copy_clip(app: &mut App, id: &str) -> Task<Msg> {
    let now = now_millis();
    let mut capture = Capture::default();
    match history(app).copy(id, now, &mut capture) {
        Ok(true) => match capture.0 {
            Some(text) => iced::clipboard::write(text),
            None => Task::none(),
        },
        Ok(false) => {
            app.status = "That clip is gone.".into();
            Task::none()
        }
        Err(error) => {
            app.status = error;
            Task::none()
        }
    }
}

fn paste_clip(app: &mut App, id: &str) -> Task<Msg> {
    let Some(text) = history(app).text(id).map(str::to_string) else {
        app.status = "That clip is gone.".into();
        return Task::none();
    };
    if app.panes.get(app.focused).is_none() {
        app.status = "Focus a session first, then paste.".into();
        return Task::none();
    }
    app.clips.open = false;
    super::paste::focused(app, text)
}

fn confirm_ask(app: &mut App) {
    let Some(ask) = app.clips.ask.take() else {
        return;
    };
    let result = match ask {
        ClipAsk::Delete { id, .. } => history(app).remove(&id),
        ClipAsk::Clear { .. } => history(app).clear_unpinned().map(|_| ()),
    };
    if let Err(error) = result {
        app.status = error;
    }
}

pub(super) fn update_notes(app: &mut App, message: NotesMsg) -> Task<Msg> {
    match message {
        NotesMsg::Toggle => open_notes_toggle(app),
        NotesMsg::SetUnreadOnly(on) => {
            app.notes.unread_only = on;
            app.notes.older = false;
        }
        NotesMsg::SetSource(source) => {
            app.notes.source = source;
            app.notes.older = false;
        }
        NotesMsg::ShowOlder => app.notes.older = true,
        NotesMsg::MarkRead => app.notes.fresh.clear(),
        NotesMsg::Jump(id) => return jump_to_notice(app, id),
        NotesMsg::AskClear => app.notes.ask_clear = !app.notes.rows.is_empty(),
        NotesMsg::ConfirmClear => {
            app.notes.ask_clear = false;
            match notify_history::clear(&data_dir()) {
                Ok(()) => {
                    app.notes.rows.clear();
                    app.notes.fresh.clear();
                }
                Err(error) => app.status = error,
            }
        }
        NotesMsg::CancelClear => app.notes.ask_clear = false,
    }
    Task::none()
}

/// Opening the list takes what is unread as the new entries, then marks the saved list read, as Dawsha 1 does.
fn open_notes_toggle(app: &mut App) {
    app.notes.open = !app.notes.open;
    app.notes.ask_clear = false;
    if !app.notes.open {
        app.notes.fresh.clear();
        return;
    }
    app.clips.open = false;
    close_other_menus(app);
    let folder = app.notification_folder.clone().unwrap_or_else(data_dir);
    let loaded = notify_history::rows(&folder);
    app.notes.fresh = loaded
        .iter()
        .filter(|row| !row.read)
        .map(|row| row.id)
        .collect();
    app.notes.unread_only = false;
    app.notes.source = None;
    app.notes.older = false;
    if let Err(error) = notify_history::mark_read(&folder) {
        app.status = error;
    }
    app.notes.rows = notify_history::rows(&folder);
}

/// The open pane a notice belongs to. Session numbers start over with a new supervisor, so a pane that started after
/// the notice was sent is another session that was given the same number.
pub fn notice_pane(app: &App, entry: &HistoryRow) -> Option<usize> {
    let pane = entry.pane_id.as_ref()?;
    app.panes.iter().position(|p| {
        p.snapshot.session.0.to_string() == *pane
            && p.launch.as_ref().is_some_and(|launch| {
                i64::try_from(launch.started_at).is_ok_and(|at| at <= entry.at)
            })
    })
}

/// Closes the list and does what the notice's button says: goes to its session or screen, or undoes it.
fn jump_to_notice(app: &mut App, id: i64) -> Task<Msg> {
    let entry = app.notes.rows.iter().find(|row| row.id == id);
    let Some((_, msg)) = entry.and_then(|entry| super::notes_history::action(app, entry)) else {
        return Task::none();
    };
    app.notes.open = false;
    app.notes.live.remove(&id);
    super::background::close_settings(app);
    super::update(app, msg)
}
