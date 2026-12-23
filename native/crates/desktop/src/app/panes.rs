//! The panes: their sizes in the window, closing them, and removing them from the list.

use super::{position, App};
use crate::layout::Rect;
use crate::pane::name_panes;
use crate::theme::{GAP, PANE_FOOT};
use dawsha_core::message::Message;

pub(super) fn next_size(app: &App) -> (u16, u16) {
    if super::sessions::single(app.layout) {
        return app.cells_for(app.grid_area());
    }
    let awake = (0..app.panes.len()).filter(|&i| app.awake(i)).count();
    let rects = app.grid_rects(awake + 1);
    rects.last().map_or((80, 24), |r| app.cells_for(*r))
}

pub(super) fn resize_all(app: &mut App) {
    app.live.footers = super::live_info::footers(app, &app.visible());
    // Hidden panes (focus layout) keep their size until they are shown again.
    let changes: Vec<Message> = app
        .visible()
        .into_iter()
        .filter_map(|(i, rect)| app.panes.get(i).map(|pane| (pane, rect)))
        .filter(|(pane, _)| !pane.ended())
        .filter_map(|(pane, rect)| {
            let session = pane.snapshot.session;
            let chrome = super::quiet::chrome(app, session);
            let foot = if app.live.footers.contains(&session) {
                PANE_FOOT
            } else {
                0.0
            };
            let drawn = super::drawer::height(app, session, rect.h);
            let cell = app.pane_cell(pane);
            let (cols, rows) = app.cells_at(
                cell,
                Rect {
                    w: (rect.w - 2.0 * chrome.margin).max(1.0),
                    h: (rect.h - foot - chrome.extra_height() - drawn).max(1.0),
                    ..rect
                },
            );
            let changed = (cols, rows) != (pane.snapshot.cols, pane.snapshot.rows);
            changed.then_some(Message::Resize {
                session: pane.snapshot.session,
                cols,
                rows,
            })
        })
        .collect();
    for message in changes {
        app.send(message);
    }
    for (i, rect) in app.visible() {
        let Some(owner) = app.panes.get(i).map(|pane| pane.snapshot.session) else {
            continue;
        };
        let drawn = super::drawer::height(app, owner, rect.h);
        if drawn > 0.0 {
            let screen = drawn - super::drawer::GRIP - super::drawer::HEAD;
            let (cols, rows) = app.cells_for(Rect {
                h: (screen + crate::theme::PANE_HEADER).max(1.0),
                ..rect
            });
            super::drawer::resize(app, owner, cols, rows);
        }
    }
}

pub(super) fn ask_close(app: &mut App, i: usize) {
    let Some(pane) = app.panes.get(i) else { return };
    if pane.ended() {
        remove_pane(app, i);
    } else if app.settings.confirm_close {
        app.confirm_close = Some(pane.snapshot.session);
    } else {
        let session = pane.snapshot.session;
        app.send(Message::Kill { session });
        remove_pane(app, i);
    }
}

pub(super) fn confirm_close(app: &mut App) {
    let Some(session) = app.confirm_close.take() else {
        return;
    };
    app.send(Message::Kill { session });
    if let Some(i) = position(app, session) {
        remove_pane(app, i);
    }
}

pub(super) fn remove_pane(app: &mut App, i: usize) {
    if i < app.panes.len() {
        super::care::forget(app, i);
        let session = app.panes[i].snapshot.session;
        app.term.pictures.remove(&session);
        app.term.cache.remove(&session);
        app.panes.remove(i);
        app.focused = app.focused.min(app.panes.len().saturating_sub(1));
        name_panes(&mut app.panes);
        resize_all(app);
        super::restore::write(app);
    }
}

/// The name of the session waiting for confirmation, for the dialog.
pub fn confirm_name(app: &App) -> Option<String> {
    let session = app.confirm_close?;
    position(app, session).map(|i| app.panes[i].name.clone())
}

/// The share of a maximised view a pinned pane takes, as in the released app.
const SIDE_SHARE: f32 = 0.32;

impl App {
    /// The pinned pane that stands beside the maximised one.
    pub(super) fn side_pane(&self) -> Option<usize> {
        let shown = self.focused.min(self.panes.len().checked_sub(1)?);
        (0..self.panes.len()).find(|&i| i != shown && self.awake(i) && self.panes[i].mine.pinned)
    }

    pub(super) fn with_side_pane(&self) -> Vec<(usize, Rect)> {
        let area = self.grid_area();
        let shown = self.focused.min(self.panes.len() - 1);
        let Some(side) = self.side_pane().filter(|_| self.awake(shown)) else {
            return Vec::new();
        };
        let width = (area.w * SIDE_SHARE).floor();
        let main = Rect {
            w: area.w - width - GAP,
            ..area
        };
        let beside = Rect {
            x: area.x + main.w + GAP,
            w: width,
            ..area
        };
        vec![(shown, main), (side, beside)]
    }
}
