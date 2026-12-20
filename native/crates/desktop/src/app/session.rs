//! The Session tab's messages: reading the focused pane's session log and the files it wrote. The read runs off the window's
//! thread, and a read that is still running is not started again.

use super::{App, Msg};
use crate::session_outputs::SessionOutput;
use crate::session_service::load_outputs;
use dawsha_timeline::log_tail::LogRequest;
use iced::Task;
use std::time::Instant;

/// Reads the focused pane's session log, unless a read is already running.
pub(super) fn session_read(app: &mut App) -> Task<Msg> {
    if app.panel.session.loading {
        return Task::none();
    }
    app.panel.session.loading = true;
    let homes = app.locations.sessions.clone();
    let request = focused_request(app);
    Task::perform(
        async move { load_outputs(homes.as_ref(), request) },
        Msg::SessionLoaded,
    )
}

/// The read finished: the files the session wrote, or why the log could not be read.
pub(super) fn session_loaded(app: &mut App, result: Result<Vec<SessionOutput>, String>) {
    let state = &mut app.panel.session;
    state.loading = false;
    state.loaded = true;
    state.loaded_at = Some(Instant::now());
    match result {
        Ok(outputs) => {
            state.outputs = outputs;
            state.error = None;
        }
        Err(error) => state.error = Some(error),
    }
}

/// The log the focused pane's session is written to. The window does not yet learn which agent session a pane runs, so
/// there is no log to read and the tab lists nothing until it does.
fn focused_request(_app: &App) -> Option<LogRequest> {
    None
}
