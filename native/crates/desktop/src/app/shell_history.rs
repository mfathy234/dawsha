//! Shell command history: capture submitted shell lines and load the project's saved commands away from the window thread.

use super::{App, Msg};
use dawsha_core::ids::SessionId;
use dawsha_store::shell_history::{ShellHistory, ShellHistoryEntry};
use iced::Task;
use std::path::PathBuf;

/// State for the shell history picker.
#[derive(Debug, Default)]
pub struct ShellHistoryState {
    /// Whether the picker is open.
    pub open: bool,
    /// The folder whose history is loaded.
    pub folder: Option<String>,
    /// The saved commands, newest first.
    pub entries: Option<Vec<ShellHistoryEntry>>,
    /// Whether the first read is still running.
    pub loading: bool,
    /// The newest load request; late project results are ignored.
    pub request: u64,
}

/// Loads this project's history from Dawsha's data folder.
pub(super) fn load(folder: String, request: u64) -> Task<Msg> {
    let project = folder.clone();
    Task::perform(
        async move {
            let root = dawsha_supervisor::paths::data_dir();
            let history = ShellHistory::open(&root);
            history.list(&folder)
        },
        move |entries| Msg::ShellHistoryLoaded {
            folder: project,
            request,
            entries,
        },
    )
}

/// Records one submitted command without doing file work on the window thread.
pub(super) fn save(folder: String, command: String, at: i64) -> Task<Msg> {
    Task::perform(
        async move {
            let root: PathBuf = dawsha_supervisor::paths::data_dir();
            let mut history = ShellHistory::open(&root);
            history
                .add(&folder, &command, &folder, at)
                .map_err(|error| format!("Could not save shell history: {error}"))
        },
        Msg::ShellHistorySaved,
    )
}

/// The current project's folder, or the supervisor's default folder when none is selected.
pub(super) fn project_folder(app: &App) -> String {
    app.panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone())
        .filter(|folder| !folder.is_empty())
        .or_else(|| app.settings.folder.clone())
        .unwrap_or_default()
}

/// Updates the shell line the person is typing and saves each submitted command off-thread.
pub(super) fn capture_input(app: &mut App, bytes: &[u8]) -> Vec<Task<Msg>> {
    let Some(pane) = app.panes.get(app.focused) else {
        return Vec::new();
    };
    if pane.kind != crate::pane::Kind::Shell {
        return Vec::new();
    }
    let session: SessionId = pane.snapshot.session;
    let folder = pane
        .launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .filter(|folder| !folder.is_empty())
        .or_else(|| app.settings.folder.clone())
        .unwrap_or_default();
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Vec::new();
    };
    let mut tasks = Vec::new();
    for character in text.chars() {
        if character == '\r' || character == '\n' {
            let draft = app.shell_drafts.entry(session).or_default();
            let command = std::mem::take(draft);
            if dawsha_store::shell_history::valid_history_command(&command) {
                tasks.push(save(folder.clone(), command, crate::services::now_millis()));
            }
        } else if character == '\u{8}' || character == '\u{7f}' {
            if let Some(draft) = app.shell_drafts.get_mut(&session) {
                draft.pop();
            }
        } else if !character.is_control() {
            app.shell_drafts.entry(session).or_default().push(character);
        }
    }
    tasks
}
