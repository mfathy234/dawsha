//! Shell command history: save finished commands and load the project's saved commands away from the window thread.

use super::{App, Msg};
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

/// Records a command reported as finished by the shell integration.
#[allow(dead_code)] // The terminal event wiring is scheduled for the next sessions task.
pub(super) fn command_finished(
    project_id: String,
    _session: dawsha_core::ids::SessionId,
    command: String,
    cwd: String,
) -> Task<Msg> {
    Task::perform(
        async move {
            let root: PathBuf = dawsha_supervisor::paths::data_dir();
            let mut history = ShellHistory::open(&root);
            history
                .add(&project_id, &command, &cwd, crate::services::now_millis())
                .map_err(|error| format!("Could not save shell history: {error}"))
        },
        Msg::ShellHistorySaved,
    )
}

/// The current project's folder, or the supervisor's default folder when none is selected.
pub(super) fn project_folder(app: &App) -> String {
    app.settings
        .folder
        .clone()
        .or_else(|| {
            app.panes
                .get(app.focused)
                .and_then(|pane| pane.launch.as_ref())
                .map(|launch| launch.cwd.clone())
        })
        .unwrap_or_default()
}
