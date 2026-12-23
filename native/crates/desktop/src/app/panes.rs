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
    let awake = (0..app.panes.len())
        .filter(|&i| app.awake(i) && !app.panes[i].behind)
        .count();
    let rects = app.grid_rects(awake + 1);
    rects.last().map_or((80, 24), |r| app.cells_for(*r))
}

pub(super) fn resize_all(app: &mut App) {
    app.live.footers = super::live_info::footers(app, &app.visible());
    // Hidden panes (focus layout) keep their size until they are shown again.
    let changes: Vec<Message> = app
        .visible()
        .into_iter()
        .filter_map(|(i, rect)| app.panes.get(i).map(|pane| (i, pane, rect)))
        .filter(|(_, pane, _)| !pane.ended())
        .filter_map(|(i, pane, rect)| {
            let session = pane.snapshot.session;
            let chrome = super::quiet::chrome(app, session);
            let foot = if app.live.footers.contains(&session) {
                PANE_FOOT
            } else {
                0.0
            };
            let drawn = super::drawer::height(app, session, rect.h);
            let (cols, rows) = app.cells_for(Rect {
                w: (rect.w - 2.0 * chrome.margin).max(1.0),
                h: (rect.h
                    - foot
                    - chrome.extra_height()
                    - drawn
                    - super::tabs::bar_height(app, i))
                .max(1.0),
                ..rect
            });
            let changed = (cols, rows) != (pane.snapshot.cols, pane.snapshot.rows);
            changed.then_some(Message::Resize {
                session: pane.snapshot.session,
                cols,
                rows,
            })
        })
        .collect();
    let shown: Vec<(dawsha_core::ids::SessionId, (u16, u16))> = app
        .visible()
        .into_iter()
        .filter_map(|(i, _)| app.panes.get(i))
        .flat_map(|front| {
            let size = changes
                .iter()
                .find_map(|message| match message {
                    Message::Resize {
                        session,
                        cols,
                        rows,
                    } if *session == front.snapshot.session => Some((*cols, *rows)),
                    _ => None,
                })
                .unwrap_or((front.snapshot.cols, front.snapshot.rows));
            app.panes
                .iter()
                .filter(move |tab| {
                    tab.behind
                        && !tab.ended()
                        && super::tabs::group_of(tab) == super::tabs::group_of(front)
                        && (tab.snapshot.cols, tab.snapshot.rows) != size
                })
                .map(move |tab| (tab.snapshot.session, size))
        })
        .collect();
    for message in changes {
        app.send(message);
    }
    for (session, (cols, rows)) in shown {
        app.send(Message::Resize {
            session,
            cols,
            rows,
        });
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
        close_by_user(app, i);
    } else if app.settings.confirm_close {
        app.confirm_close = Some(pane.snapshot.session);
    } else {
        let session = pane.snapshot.session;
        app.send(Message::Kill { session });
        close_by_user(app, i);
    }
}

pub(super) fn confirm_close(app: &mut App) {
    let Some(session) = app.confirm_close.take() else {
        return;
    };
    app.send(Message::Kill { session });
    if let Some(i) = position(app, session) {
        close_by_user(app, i);
    }
}

/// Removes a pane the person closed, offering to open its agent session again.
fn close_by_user(app: &mut App, i: usize) {
    super::tabs::closing(app, i, true);
    remove_pane(app, i);
    super::tabs::save(app);
}

pub(super) fn remove_pane(app: &mut App, i: usize) {
    if i < app.panes.len() {
        super::tabs::closing(app, i, false);
        super::care::forget(app, i);
        let session = app.panes[i].snapshot.session;
        let group = super::tabs::group_of(&app.panes[i]);
        let was_focused = app.focused == i;
        app.term.pictures.remove(&session);
        app.term.cache.remove(&session);
        app.panes.remove(i);
        if i < app.focused {
            app.focused -= 1;
        }
        app.focused = app.focused.min(app.panes.len().saturating_sub(1));
        super::tabs::removed(app, i, group, was_focused);
        name_panes(&mut app.panes);
        resize_all(app);
    }
}

/// The name of the session waiting for confirmation, for the dialog.
pub fn confirm_name(app: &App) -> Option<String> {
    let session = app.confirm_close?;
    position(app, session).map(|i| app.panes[i].name.clone())
}
