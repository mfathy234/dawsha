//! Mouse input over the panes: hovering, selecting text, double clicks and the scroll wheel.

use super::App;
use crate::selection::{word_at, Point, Selection};
use crate::theme::PANE_PAD;
use dawsha_core::ids::SessionId;
use dawsha_core::message::{Message, MouseInput, MouseKind, MouseMode};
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
    let moved = app.hover.get() != Some((i, cell));
    app.hover.set(Some((i, cell)));
    app.term.pointer.set(point);
    if at_left_edge(app, i, point) {
        if let Some(session) = app.panes.get(i).map(|p| p.snapshot.session) {
            super::term_tools::hover_left_edge(app, session);
        }
    }
    if moved {
        if let Some(session) = app.panes.get(i).map(|p| p.snapshot.session) {
            if app.term.mouse_held == Some(session) {
                tell(app, session, MouseKind::Drag, cell);
            } else if reads(app, i, MouseMode::Motion) && !app.dragging {
                tell(app, session, MouseKind::Move, cell);
            }
        }
    }
    if app.dragging && i == app.focused {
        if let Some(pane) = app.panes.get_mut(i) {
            pane.selection = pane.selection.map(|s| s.extended(cell));
        }
    }
}

fn at_left_edge(app: &App, i: usize, point: iced::Point) -> bool {
    point.x < PANE_PAD + cell_of(app, i).0
}

/// Whether a move of the pointer over pane `i` needs [`hover`], which redraws everything. Any other move is only
/// remembered, for the press or the wheel that may follow it.
pub(super) fn noted(app: &App, i: usize, point: iced::Point) -> bool {
    let cell = cell_at(app, i, point);
    let was = app.hover.get();
    let edge = at_left_edge(app, i, point);
    let was_edge =
        was.is_some_and(|(pane, _)| pane == i) && at_left_edge(app, i, app.term.pointer.get());
    if was == Some((i, cell)) && edge == was_edge {
        app.term.pointer.set(point);
        return false;
    }
    let link = |cell: Point| {
        app.panes
            .get(i)
            .and_then(|pane| crate::web_links::at(pane, cell.row, cell.col))
            .map(|found| (cell.row, found.url))
    };
    let before = was.filter(|(pane, _)| *pane == i);
    let needed = app.dragging
        || app.term.mouse_held.is_some()
        || app.modifiers.command()
        || edge
        || was_edge
        || reads(app, i, MouseMode::Motion)
        || before.and_then(|(_, cell)| link(cell)) != link(cell);
    if !needed {
        app.hover.set(Some((i, cell)));
        app.term.pointer.set(point);
    }
    needed
}

/// Whether pane `i`'s program is to be told what the mouse does. Shift keeps it for selecting text, and a view that is
/// scrolled back does not show what the program would answer about.
fn reads(app: &App, i: usize, least: MouseMode) -> bool {
    !app.modifiers.shift()
        && app.panes.get(i).is_some_and(|pane| {
            !pane.ended()
                && pane.offset == 0
                && app.term.mouse.get(&pane.snapshot.session) >= Some(&least)
        })
}

fn tell(app: &mut App, session: SessionId, kind: MouseKind, cell: Point) {
    let (Ok(col), Ok(row)) = (u16::try_from(cell.col), u16::try_from(cell.row)) else {
        return;
    };
    let modifiers = app.modifiers;
    let modifiers = u8::from(modifiers.shift()) * 4
        + u8::from(modifiers.alt()) * 8
        + u8::from(modifiers.control()) * 16;
    app.send(Message::Mouse {
        session,
        input: MouseInput {
            kind,
            col,
            row,
            modifiers,
        },
    });
}

/// The left button went up.
pub(super) fn release(app: &mut App) {
    app.dragging = false;
    if let Some(session) = app.term.mouse_held.take() {
        let cell = app
            .hover
            .get()
            .map_or(Point { row: 0, col: 0 }, |(_, cell)| cell);
        tell(app, session, MouseKind::Release, cell);
    }
}

/// Gives a turn of the wheel to a program that reads it; false when the view is to scroll instead.
pub(super) fn wheel_to_program(
    app: &mut App,
    session: SessionId,
    notches: f32,
    cell: Option<Point>,
) -> bool {
    if !app.term.mouse.contains_key(&session) {
        return false;
    }
    let turn = whole_lines(&mut app.term.wheel_rest, session, notches);
    if turn != 0 {
        let cell = cell.unwrap_or(Point { row: 0, col: 0 });
        tell(app, session, MouseKind::Wheel(turn), cell);
    }
    true
}

pub(super) fn press(app: &mut App, i: usize) {
    if i >= app.panes.len() {
        return;
    }
    let cell = app.hover.get().filter(|(p, _)| *p == i).map(|(_, c)| c);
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
    // A release outside the pane is not seen: end that press before the next one.
    release(app);
    if let (Some(cell), true) = (cell, reads(app, i, MouseMode::Clicks)) {
        let pane = &mut app.panes[i];
        pane.selection = None;
        let session = pane.snapshot.session;
        app.term.mouse_held = Some(session);
        tell(app, session, MouseKind::Press, cell);
        return;
    }
    if let (Some(cell), Some(pane)) = (cell, app.panes.get_mut(i)) {
        pane.selection = Some(Selection::new(cell));
        app.dragging = true;
    }
}

pub(super) fn select_word(app: &mut App, i: usize) {
    if reads(app, i, MouseMode::Clicks) {
        return;
    }
    let Some((_, cell)) = app.hover.get().filter(|(p, _)| *p == i) else {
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
    if reads(app, i, MouseMode::WheelKeys) {
        let cell = app
            .hover
            .get()
            .filter(|(p, _)| *p == i)
            .map(|(_, cell)| cell);
        app.focused = i;
        wheel_to_program(app, session, lines / WHEEL_LINES, cell);
        return;
    }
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
