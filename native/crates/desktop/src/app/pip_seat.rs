//! Pip's seat at the end of the bottom right pane's foot. The foot's words stop before it.

use super::{App, Layout};
use dawsha_core::ids::SessionId;

/// Under this pane width Pip is small in its seat.
const NARROW: f32 = 520.0;
const SMALL: f32 = 40.0;
/// From the pane's end and from its bottom.
const END: f32 = 8.0;
const BOTTOM: f32 = 2.0;
/// What the foot keeps free beyond Pip's own width.
const AIR: f32 = 20.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Seat {
    pub session: SessionId,
    /// Pip's top left corner in the window.
    pub at: (f32, f32),
    pub size: f32,
    /// What the second companion takes at its left.
    pub beside: f32,
}

impl Seat {
    /// The room the foot leaves free at its end.
    pub fn room(&self) -> f32 {
        self.beside + self.size + AIR
    }
}

/// The seat, while Pip was not moved elsewhere and the bottom right pane has a foot.
pub(crate) fn seat(app: &App) -> Option<Seat> {
    let pages = matches!(
        app.layout,
        Layout::Grid | Layout::Focus | Layout::Panel | Layout::Chat
    );
    if !pages
        || !app.settings.companion
        || app.settings.pip.spot.is_some()
        || app.show_settings
        || app.recording_replay.is_some()
    {
        return None;
    }
    let (index, rect) = app.visible().into_iter().max_by(|(_, a), (_, b)| {
        (a.y + a.h)
            .total_cmp(&(b.y + b.h))
            .then((a.x + a.w).total_cmp(&(b.x + b.w)))
    })?;
    let session = app.panes.get(index)?.snapshot.session;
    if !app.live.footers.contains(&session) {
        return None;
    }
    let set = app.settings.pip.size.pixels();
    let two = beside(app, set);
    let margin = (rect.w - crate::view::chat_column(rect.w)) / 2.0;
    // A chat's message box is never under a large Pip.
    let tight = rect.w < NARROW
        || app.side_chats.open.contains_key(&session)
        || (app.chat.shown(session) && margin < two + set + END);
    let size = if tight { set.min(SMALL) } else { set };
    let left = app.sidebar_width() + crate::theme::GAP + rect.x;
    let top = app.top_height() + crate::theme::GAP + rect.y;
    Some(Seat {
        session,
        at: (left + rect.w - END - size, top + rect.h - BOTTOM - size),
        size,
        beside: beside(app, size),
    })
}

/// What the second companion takes at the left of one of this size; nothing without one.
pub(crate) fn beside(app: &App, size: f32) -> f32 {
    crate::view::companion::wide(app, size) - size
}

/// Pip's size now: the seat's while it sits or walks back there, else the chosen one.
pub(crate) fn size(app: &App) -> f32 {
    let away = app
        .pip_ui
        .drag
        .get()
        .is_some_and(|drag| drag.held_at().is_some())
        || app.pip_life.walk.is_some_and(|walk| !walk.home);
    seat(app)
        .filter(|_| !away)
        .map_or_else(|| app.settings.pip.size.pixels(), |seat| seat.size)
}
