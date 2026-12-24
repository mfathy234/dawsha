//! The gutters of Calm focus: where they stand, and dragging, resetting and keying them. The
//! terminals are resized once the drag rests.

use super::panes::resize_all;
use super::prefs::save_now;
use super::{App, Msg};
use crate::layout::Rect;
use crate::splits::{apply_delta, equal, shape_key, Axis, Split, STEP};
use crate::theme::GAP;
use iced::keyboard::{self, key::Named, Key};
use std::time::{Duration, Instant};

/// How long the pointer rests before the terminals follow it.
const REST: Duration = Duration::from_millis(150);

#[derive(Debug, Default)]
pub struct GutterState {
    /// The gutter the arrow keys move.
    pub focused: Option<(Axis, usize)>,
    /// The sizes when the drag began.
    held: Option<Split>,
    dragged: bool,
    resize_at: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
pub enum GutterMsg {
    Start(Axis, usize),
    /// How far the pointer went since the press.
    Drag(f32),
    End,
    Reset(Axis, usize),
}

/// One gutter and the sizes it moves.
#[derive(Debug, Clone)]
pub struct Gutter {
    pub axis: Axis,
    pub boundary: usize,
    pub area: Rect,
}

/// The Calm focus grid as it stands now: its shape, its shares and the pixels they divide.
struct Calm {
    key: String,
    split: Split,
    width: f32,
    height: f32,
    rects: Vec<Rect>,
    large: usize,
}

fn calm(app: &App) -> Option<Calm> {
    if app.layout != super::Layout::Grid
        || app.settings.sessions.grid_style != crate::sessions_prefs::GridStyle::Focus
        || !super::compare::groups(app).is_empty()
    {
        return None;
    }
    let shown = app.visible();
    let count = shown.len();
    let area = app.grid_area();
    let (min_w, min_h) = (app.min_pane_width(), app.min_pane_height());
    let large = app.large_pane();
    let large = shown.iter().position(|(i, _)| *i == large).unwrap_or(0);
    let siblings = count.checked_sub(1)?;
    let key = shape_key(2, siblings, "b");
    let saved = app.settings.care.split(&key);
    let rects = crate::calm_layout::calm(count, large, area, GAP, min_w, min_h, &saved)?;
    let width = area.w - GAP;
    let height = area.h - GAP * (siblings as f32 - 1.0);
    let split = crate::calm_layout::shares(siblings, &saved, width, height, min_w, min_h);
    Some(Calm {
        key,
        split,
        width,
        height,
        rects,
        large,
    })
}

/// The gutters between the panes on screen.
pub fn gutters(app: &App) -> Vec<Gutter> {
    let Some(calm) = calm(app) else {
        return Vec::new();
    };
    let area = app.grid_area();
    let left = calm.width * calm.split.cols[0];
    let mut found = vec![Gutter {
        axis: Axis::Cols,
        boundary: 0,
        area: Rect {
            x: area.x + left,
            y: area.y,
            w: GAP,
            h: area.h,
        },
    }];
    let side: Vec<Rect> = calm
        .rects
        .iter()
        .enumerate()
        .filter_map(|(i, r)| (i != calm.large).then_some(*r))
        .collect();
    let above = side.len().saturating_sub(1);
    found.extend(side.iter().take(above).enumerate().map(|(i, r)| Gutter {
        axis: Axis::Rows,
        boundary: i,
        area: Rect {
            x: r.x,
            y: r.y + r.h,
            w: r.w,
            h: GAP,
        },
    }));
    found
}

fn default_of(split: &Split, axis: Axis) -> Vec<f32> {
    match axis {
        Axis::Cols => vec![crate::calm_layout::LARGE, 1.0 - crate::calm_layout::LARGE],
        Axis::Rows => equal(split.rows.len()),
    }
}

/// Keeps new shares for the shape; a shape back at its opening sizes is forgotten.
fn keep(app: &mut App, key: &str, split: &Split) {
    let same = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);
    let opening = same(&split.cols, &default_of(split, Axis::Cols))
        && same(&split.rows, &default_of(split, Axis::Rows));
    app.settings
        .care
        .set_split(key, (!opening).then_some(split));
}

fn moved(
    app: &App,
    from: &Split,
    axis: Axis,
    boundary: usize,
    delta: f32,
) -> Option<(String, Split)> {
    let calm = calm(app)?;
    let (total, min) = match axis {
        Axis::Cols => (calm.width, app.min_pane_width()),
        Axis::Rows => (calm.height, app.min_pane_height()),
    };
    let sizes = apply_delta(from.axis(axis), boundary, delta, total, min);
    Some((calm.key, from.with(axis, sizes)))
}

fn settle_now(app: &mut App) {
    app.gutters.resize_at = None;
    resize_all(app);
    // The shares are already in the settings; this writes the file.
    save_now(app);
}

pub(super) fn tick(app: &mut App, now: Instant) {
    if app.gutters.resize_at.is_some_and(|at| now >= at) {
        app.gutters.resize_at = None;
        resize_all(app);
    }
}

/// Arrows move the focused gutter, four steps with Shift; Escape or typing lets go of it.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> bool {
    let Some((axis, boundary)) = app.gutters.focused else {
        return false;
    };
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return false;
    };
    let Key::Named(named) = key else {
        // Typing is for the terminal.
        app.gutters.focused = None;
        return false;
    };
    let step = match (axis, named) {
        (Axis::Cols, Named::ArrowLeft) | (Axis::Rows, Named::ArrowUp) => -STEP,
        (Axis::Cols, Named::ArrowRight) | (Axis::Rows, Named::ArrowDown) => STEP,
        (_, Named::Escape) => {
            app.gutters.focused = None;
            return true;
        }
        (_, Named::Shift) => return false,
        _ => {
            app.gutters.focused = None;
            return false;
        }
    };
    let step = if modifiers.shift() { step * 4.0 } else { step };
    let Some(current) = calm(app).map(|c| c.split) else {
        app.gutters.focused = None;
        return false;
    };
    if let Some((shape, next)) = moved(app, &current, axis, boundary, step) {
        keep(app, &shape, &next);
        settle_now(app);
    }
    true
}

pub(super) fn update(app: &mut App, message: GutterMsg) -> iced::Task<Msg> {
    match message {
        GutterMsg::Start(axis, boundary) => {
            app.gutters.focused = Some((axis, boundary));
            app.gutters.held = calm(app).map(|c| c.split);
            app.gutters.dragged = false;
        }
        GutterMsg::Drag(delta) => {
            let (Some((axis, boundary)), Some(from)) =
                (app.gutters.focused, app.gutters.held.clone())
            else {
                return iced::Task::none();
            };
            if let Some((shape, next)) = moved(app, &from, axis, boundary, delta) {
                keep(app, &shape, &next);
                app.gutters.dragged = true;
                app.gutters.resize_at = Some(Instant::now() + REST);
            }
        }
        GutterMsg::End => {
            app.gutters.held = None;
            // After a drag the arrows belong to the terminal again; a click alone keeps them here.
            if std::mem::take(&mut app.gutters.dragged) {
                app.gutters.focused = None;
            }
            settle_now(app);
        }
        GutterMsg::Reset(axis, _) => {
            app.gutters.focused = None;
            app.gutters.held = None;
            if let Some(calm) = calm(app) {
                let next = calm.split.with(axis, default_of(&calm.split, axis));
                keep(app, &calm.key, &next);
                settle_now(app);
            }
        }
    }
    iced::Task::none()
}
