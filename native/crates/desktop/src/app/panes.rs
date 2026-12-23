//! The panes: their sizes in the window, closing them, and removing them from the list.

use super::{position, App};
use crate::layout::Rect;
use crate::pane::name_panes;
use crate::theme::PANE_FOOT;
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
            let (cols, rows) = if app.live.footers.contains(&pane.snapshot.session) {
                app.cells_for(Rect {
                    h: (rect.h - PANE_FOOT).max(1.0),
                    ..rect
                })
            } else {
                app.cells_for(rect)
            };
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
    }
}

/// The name of the session waiting for confirmation, for the dialog.
pub fn confirm_name(app: &App) -> Option<String> {
    let session = app.confirm_close?;
    position(app, session).map(|i| app.panes[i].name.clone())
}
