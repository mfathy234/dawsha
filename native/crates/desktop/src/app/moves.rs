//! What has to be drawn a moment longer or from a moment on: the docked panel after a press on it, and a notice
//! that was closed.

use super::App;
use std::time::Instant;

#[derive(Debug, Default)]
pub struct Moves {
    /// When the docked panel was last opened (true) or closed with the page staying as it is.
    pub panel: Option<(Instant, bool)>,
    /// The status notice that just went, and when.
    pub status: Option<(Instant, String)>,
    /// The usage limit warning that just went, and when.
    pub limit: Option<(Instant, String)>,
}

/// What was on screen before a message.
pub(super) struct Shown {
    page: (super::Layout, bool, bool),
    panel: bool,
    status: Option<String>,
    limit: Option<String>,
}

pub(super) fn shown(app: &App) -> Shown {
    Shown {
        page: (
            app.layout,
            app.show_settings,
            app.recording_replay.is_some(),
        ),
        panel: app.drawer_shown(),
        status: (!app.status.is_empty()).then(|| app.status.clone()),
        limit: app.limit_warning.clone(),
    }
}

pub(super) fn settle(app: &mut App, before: Shown) {
    let now = shown(app);
    if now.panel != before.panel && now.page == before.page {
        app.moves.panel = Some((Instant::now(), now.panel));
    }
    if let (Some(words), None) = (before.status, now.status) {
        app.moves.status = Some((Instant::now(), words));
    }
    if let (Some(words), None) = (before.limit, now.limit) {
        app.moves.limit = Some((Instant::now(), words));
    }
}
