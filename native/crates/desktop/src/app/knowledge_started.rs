//! How many facts each session started with, noted once when its pane first shows.

use super::{notebook_links as links, App};
use crate::pane::{Kind, Pane};
use dawsha_core::ids::SessionId;

/// The facts a session of this pane is given now: none for a shell, a switched-off agent or project.
fn given(app: &App, pane: &Pane) -> usize {
    if !matches!(pane.kind, Kind::Claude | Kind::Codex)
        || !app.settings.knowledge.for_agent(pane.kind)
    {
        return 0;
    }
    let Some(folder) = links::pane_project(app, pane.snapshot.session) else {
        return 0;
    };
    let key = app.knowledge.key_of(&folder);
    app.knowledge
        .starts
        .as_ref()
        .and_then(|starts| starts.get(&key))
        .copied()
        .unwrap_or(0)
}

/// Notes the count for panes not seen before. It waits until the counts are read.
pub(super) fn record(app: &mut App) {
    if app.knowledge.starts.is_none() {
        return;
    }
    let fresh: Vec<(u64, usize)> = app
        .panes
        .iter()
        .filter(|pane| !app.knowledge.started.contains_key(&pane.snapshot.session.0))
        .map(|pane| (pane.snapshot.session.0, given(app, pane)))
        .collect();
    app.knowledge.started.extend(fresh);
}

/// How many facts a session started with; None when it got none.
pub fn started(app: &App, session: SessionId) -> Option<usize> {
    app.knowledge
        .started
        .get(&session.0)
        .copied()
        .filter(|count| *count > 0)
}
