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
    let awake = (0..app.panes.len())
        .filter(|&i| app.awake(i) && !app.panes[i].behind)
        .count();
    let rects = app.grid_rects(awake + 1);
    rects.last().map_or((80, 24), |r| app.cells_for(*r))
}

/// The columns and rows that fit pane `i`'s terminal when the pane stands at `rect`.
pub(crate) fn screen_cells(app: &App, i: usize, rect: Rect) -> (u16, u16) {
    let front = super::tabs::front_of(app, i);
    let chrome = super::quiet::chrome(app, front);
    let foot = if app.live.footers.contains(&front) {
        PANE_FOOT
    } else {
        0.0
    };
    let drawn = super::drawer::height(app, front, rect.h);
    let bar = super::tabs::bar_height(app, i);
    let session = app.panes[i].snapshot.session;
    let side = app
        .side_chats
        .beside(session, rect.w)
        .map_or(0.0, |width| width + super::side_chat::GAP);
    app.cells_at(
        app.pane_cell(&app.panes[i]),
        Rect {
            w: (rect.w - 2.0 * chrome.margin - side).max(1.0),
            h: (rect.h - foot - chrome.extra_height() - drawn - bar).max(1.0),
            ..rect
        },
    )
}

/// The screen rows pane `i` shows: how many are left out above, and how many fit. A screen taller
/// than the pane keeps its newest rows, down to the cursor or the last one with words.
pub(crate) fn rows_window(app: &App, i: usize) -> (usize, usize) {
    let Some(pane) = app.panes.get(i) else {
        return (0, 0);
    };
    let lines = &pane.snapshot.lines;
    let shown = app.visible().into_iter().find(|&(shown, _)| shown == i);
    let Some((_, rect)) = shown else {
        return (0, lines.len());
    };
    let fit = usize::from(screen_cells(app, i, rect).1);
    if lines.len() <= fit {
        return (0, fit);
    }
    let written = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |row| row + 1);
    let newest = written.max(usize::from(pane.snapshot.cursor.row) + 1);
    (newest.min(lines.len()).saturating_sub(fit), fit)
}

pub(super) fn resize_all(app: &mut App) {
    app.live.footers = super::live_info::footers(app, &app.visible());
    // Hidden panes (focus layout) keep their size until they are shown again.
    // Every tab of a shown pane takes its size, each with its own text size.
    let tabs: Vec<(usize, Rect)> = app
        .visible()
        .into_iter()
        .filter(|&(i, _)| i < app.panes.len())
        .flat_map(|(i, rect)| {
            super::tabs::members(app, super::tabs::group_of(&app.panes[i]))
                .into_iter()
                .map(move |tab| (tab, rect))
        })
        .collect();
    let changes: Vec<Message> = tabs
        .into_iter()
        .map(|(i, rect)| (i, &app.panes[i], rect))
        .filter(|(_, pane, _)| !pane.ended())
        .filter_map(|(i, pane, rect)| {
            let session = pane.snapshot.session;
            let (cols, rows) = screen_cells(app, i, rect);
            let changed = (cols, rows) != (pane.snapshot.cols, pane.snapshot.rows);
            changed.then_some(Message::Resize {
                session,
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
    let whole = chat_of(app, i);
    let ended = whole.iter().all(|&at| app.panes[at].ended()) && pane.ended();
    if pane.member && ended {
        close_chat(app, whole);
    } else if ended {
        close_by_user(app, i);
    } else if app.settings.confirm_close {
        app.confirm_close = Some(pane.snapshot.session);
    } else if pane.member {
        close_chat(app, whole);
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
    match position(app, session) {
        Some(i) if app.panes[i].member => close_chat(app, chat_of(app, i)),
        found => {
            app.send(Message::Kill { session });
            if let Some(i) = found {
                close_by_user(app, i);
            }
        }
    }
}

/// The panes of the chat pane `i` belongs to: its agents and nothing else that shares the pane.
pub(crate) fn chat_of(app: &App, i: usize) -> Vec<usize> {
    let Some(pane) = app.panes.get(i).filter(|pane| pane.member) else {
        return vec![i];
    };
    super::tabs::members(app, super::tabs::group_of(pane))
        .into_iter()
        .filter(|&at| app.panes[at].member)
        .collect()
}

/// Ends every agent of a chat. The one that answers is offered back.
fn close_chat(app: &mut App, panes: Vec<usize>) {
    let sessions: Vec<_> = panes
        .iter()
        .map(|&i| (app.panes[i].snapshot.session, app.panes[i].aside))
        .collect();
    for (session, aside) in sessions {
        let Some(i) = position(app, session) else {
            continue;
        };
        if !app.panes[i].ended() {
            app.send(Message::Kill { session });
        }
        super::tabs::closing(app, i, !aside);
        remove_pane(app, i);
    }
}

/// Removes a pane the person closed, offering to open its agent session again.
fn close_by_user(app: &mut App, i: usize) {
    super::tabs::closing(app, i, true);
    remove_pane(app, i);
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
        app.side_chats.open.remove(&session);
        app.panes.remove(i);
        if i < app.focused {
            app.focused -= 1;
        }
        app.focused = app.focused.min(app.panes.len().saturating_sub(1));
        super::tabs::removed(app, i, group, was_focused);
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

/// The share of a maximised view a pinned pane takes, as in Dawsha 1.
const SIDE_SHARE: f32 = 0.32;

impl App {
    /// The pinned pane that stands beside the maximised one.
    pub(super) fn side_pane(&self) -> Option<usize> {
        let shown = self.focused.min(self.panes.len().checked_sub(1)?);
        let beside = super::tabs::group_of(&self.panes[shown]);
        (0..self.panes.len()).find(|&i| {
            !self.panes[i].behind
                && super::tabs::group_of(&self.panes[i]) != beside
                && self.awake(i)
                && super::tabs::pinned(self, i)
        })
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
