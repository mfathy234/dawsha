//! Find in files form changes and asynchronous search results.

use super::{explorer, App, Msg};
use crate::files_ui::FilesMsg;
use iced::Task;

/// Searches again with the form as it is, after files changed.
pub(super) fn rerun(app: &mut App) -> Task<Msg> {
    explorer::search(app)
}

/// Handles find in files messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::SearchText(text) => {
            app.files.search.query = text;
            app.files.scm.replace_preview = None;
            Some(explorer::search(app))
        }
        FilesMsg::SearchIncludeText(text) => {
            app.files.search.include = text;
            app.files.scm.replace_preview = None;
            Some(explorer::search(app))
        }
        FilesMsg::SearchToggle(option) => {
            explorer::toggle_option(&mut app.files, option);
            app.files.scm.replace_preview = None;
            Some(explorer::search(app))
        }
        FilesMsg::SearchSubmit => Some(explorer::search(app)),
        FilesMsg::SearchDone(run, result) => {
            explorer::search_done(&mut app.files, run, result);
            Some(Task::none())
        }
        _ => None,
    }
}
