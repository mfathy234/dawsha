//! Mouse input over the panes: hovering, selecting text, double clicks and the scroll wheel.

use super::App;
use crate::selection::{word_at, Point, Selection};
use crate::theme::PANE_PAD;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::mouse::ScrollDelta;

/// Lines moved per mouse-wheel notch.
const WHEEL_LINES: f32 = 3.0;

pub(super) fn cell_of(app: &App, i: usize) -> (f32, f32) {
    app.panes
        .get(i)
        .map_or_else(|| app.cell(), |p| app.pane_cell(p))
}

fn cell_at(app: &App, i: usize, point: iced::Point) -> Point {
    let (w, h) = cell_of(app, i);
    let col = ((point.x - PANE_PAD) / w).floor().max(0.0);
    let row = ((point.y - PANE_PAD) / h).floor().max(0.0);
    // Both are small non-negative whole numbers here.
    let skip = super::rows_window(app, i).0;
    Point {
        row: row as usize + skip,
        col: col as usize,
    }
}

pub(super) fn hover(app: &mut App, i: usize, point: iced::Point) {
    let cell = cell_at(app, i, point);
    app.hover = Some((i, cell));
    app.term.pointer = point;
    if point.x < PANE_PAD + cell_of(app, i).0 {
        if let Some(session) = app.panes.get(i).map(|p| p.snapshot.session) {
            super::term_tools::hover_left_edge(app, session);
        }
    }
    if app.dragging && i == app.focused {
        if let Some(pane) = app.panes.get_mut(i) {
            pane.selection = pane.selection.map(|s| s.extended(cell));
        }
    }
}

pub(super) fn press(app: &mut App, i: usize) {
    if i >= app.panes.len() {
        return;
    }
    let cell = app.hover.filter(|(p, _)| *p == i).map(|(_, c)| c);
    if app.modifiers.command() {
        let link = cell.and_then(|c| crate::web_links::at(app.panes.get(i)?, c.row, c.col));
        if let Some(link) = link {
            // Opening is immediate, so there is no task to run.
            let _ = super::sessions::update(app, super::sessions::SessionsMsg::OpenLink(link.url));
            return;
        }
    }
    app.focused = i;
    // A press in the terminal puts away a menu that was open over it.
    if matches!(
        app.term.open,
        Some((_, crate::term_state::Open::Menu { .. }))
    ) {
        app.term.open = None;
    }
    if let (Some(cell), Some(pane)) = (cell, app.panes.get_mut(i)) {
        pane.selection = Some(Selection::new(cell));
        app.dragging = true;
    }
}

pub(super) fn select_word(app: &mut App, i: usize) {
    let Some((_, cell)) = app.hover.filter(|(p, _)| *p == i) else {
        return;
    };
    let Some(pane) = app.panes.get_mut(i) else {
        return;
    };
    let lines = &pane.snapshot.lines;
    let Some(line) = lines.get(cell.row) else {
        return;
    };
    if let Some((first, last)) = word_at(line, cell.col) {
        let start = Point {
            row: cell.row,
            col: first,
        };
        pane.selection = Some(Selection::new(start).extended(Point {
            row: cell.row,
            col: last,
        }));
    }
    app.dragging = false;
    let session = pane.snapshot.session;
    super::term_tools::ask(app, session, crate::term_state::Want::Select(cell.row));
}

pub(super) fn wheel(app: &mut App, i: usize, delta: ScrollDelta) {
    if app.modifiers.control() {
        let turn = match delta {
            ScrollDelta::Lines { y, .. } | ScrollDelta::Pixels { y, .. } => y,
        };
        if turn != 0.0 {
            app.focused = i.min(app.panes.len().saturating_sub(1));
            let _ = super::zoom::zoom(app, app.focused, if turn > 0.0 { 1 } else { -1 });
        }
        return;
    }
    let (_, cell_h) = cell_of(app, i);
    let lines = match delta {
        ScrollDelta::Lines { y, .. } => y * WHEEL_LINES,
        ScrollDelta::Pixels { y, .. } => y / cell_h,
    };
    let Some(session) = app.panes.get(i).map(|p| p.snapshot.session) else {
        return;
    };
    // The cast cannot overflow: a turn is a few lines.
    let lines = whole_lines(&mut app.term.wheel_rest, session, lines) as f32;
    if lines != 0.0 {
        app.focused = i.min(app.panes.len().saturating_sub(1));
        // A wheel notch is a few lines; the cast cannot overflow.
        app.term.wheeled_back = (lines > 0.0)
            .then(|| app.panes.get(app.focused).map(|p| p.snapshot.session))
            .flatten();
        scroll_focused(app, lines as i32);
    }
}

/// The whole lines a turn of the wheel or a touchpad adds up to; what is left over waits for the next movement in the
/// same pane and direction.
pub(super) fn whole_lines(
    rest: &mut Option<(SessionId, f32)>,
    session: SessionId,
    lines: f32,
) -> i32 {
    let carried = rest
        .filter(|(of, left)| *of == session && left * lines >= 0.0)
        .map_or(0.0, |(_, left)| left);
    let total = carried + lines;
    let whole = total.trunc();
    *rest = Some((session, total - whole));
    whole as i32
}

/// Scrolls the focused pane; i32::MAX / i32::MIN mean one screen up / down.
pub(super) fn scroll_focused(app: &mut App, lines: i32) {
    let Some(pane) = app.panes.get_mut(app.focused) else {
        return;
    };
    if pane.ended() {
        return;
    }
    let page = i32::from(pane.snapshot.rows.max(2)) - 1;
    let lines = match lines {
        i32::MAX => page,
        i32::MIN => -page,
        n => n,
    };
    pane.selection = None;
    let session = pane.snapshot.session;
    app.send(Message::Scroll { session, lines });
}
