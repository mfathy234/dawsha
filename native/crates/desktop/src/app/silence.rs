//! Which panes have gone silent, for the sidebar, the board and the pane's header.

use super::App;
use crate::pane::Pane;

/// The minutes the pane's working session has said nothing, when that is long enough to mark.
pub fn silent_minutes(app: &App, pane: &Pane) -> Option<u64> {
    let state = super::sidebar::pane_state(pane);
    let (changed, running) = app
        .todo_cache
        .get(&pane.snapshot.session)
        .map_or((None, false), super::todo_feed::CachedLog::activity);
    crate::silence::silent_minutes(
        state,
        pane.output_at.elapsed(),
        changed.and_then(|at| at.elapsed().ok()),
        running,
    )
}
