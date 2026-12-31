//! The Mini window's view model: one row per session with its status pill, and the waiting count.
//! Dawsha 1's Mini window lists sessions needing you first, then working ones, then the rest; the
//! same order is used here. Pure, so it is tested without a window.

use crate::pane::{Kind, Pane};
use crate::settings::MiniBounds;
use dawsha_status::rules::RuleState;
use iced::window;
use iced::{Point, Size};

/// The Mini window's size when it has never been placed.
pub const DEFAULT_SIZE: Size = Size::new(360.0, 480.0);
/// The smallest and largest sizes the Mini window may take.
pub const MIN_SIZE: Size = Size::new(300.0, 120.0);
/// The header and the padding round it.
pub const FOLDED_HEIGHT: f32 = 52.0;
pub const MAX_SIZE: Size = Size::new(480.0, 640.0);

/// The status shown beside a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pill {
    NeedsYou,
    Working,
    Idle,
    Ended,
}

impl Pill {
    /// The words on the pill.
    pub fn label(self) -> &'static str {
        match self {
            Pill::NeedsYou => "Needs you",
            Pill::Working => "Working",
            Pill::Idle => "Idle",
            Pill::Ended => "Exited",
        }
    }

    /// Lower ranks come first in the list.
    fn rank(self) -> u8 {
        match self {
            Pill::NeedsYou => 0,
            Pill::Working => 1,
            Pill::Idle | Pill::Ended => 2,
        }
    }
}

/// The status pill for a pane: an ended program is Ended; otherwise the screen's activity decides.
/// A shell has no activity and reads as Idle.
pub fn pill_for(pane: &Pane) -> Pill {
    if pane.ended() {
        return Pill::Ended;
    }
    match pane.activity {
        Some(RuleState::Blocked) => Pill::NeedsYou,
        Some(RuleState::Working) => Pill::Working,
        Some(RuleState::Idle) | None => Pill::Idle,
    }
}

/// The exact permission prompt to attach to Mini's Allow and Deny buttons, if one is visible.
pub fn permission_prompt(pane: &Pane) -> Option<String> {
    let agent = pane.kind.agent()?;
    if pane.ended() {
        return None;
    }
    let lines = pane.live_lines();
    let tail = crate::pane::status_tail(lines);
    dawsha_status::rules::detect_permission_prompt(&tail, agent).then_some(tail)
}

/// One session in the Mini window's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The index of the pane in the window's pane list, for focusing it.
    pub pane: usize,
    pub title: String,
    pub kind: Kind,
    pub pill: Pill,
    /// Steps done and steps in all of the session's to-do list, when it has one.
    pub progress: Option<(usize, usize)>,
    /// Files changed, lines added and lines removed in the session's repository, when any are.
    pub changes: Option<(usize, u64, u64)>,
}

/// How far a session's list has come: the to-do file's own count, else the steps read from its log.
pub fn progress_of(
    todo: Option<&dawsha_chat::todo::Progress>,
    plan: Option<&[crate::chat_log::PlanLine]>,
) -> Option<(usize, usize)> {
    if let Some(todo) = todo.filter(|todo| todo.total > 0) {
        return Some((todo.done.min(todo.total), todo.total));
    }
    let plan = plan.filter(|plan| !plan.is_empty())?;
    let done = plan
        .iter()
        .filter(|step| step.status == "completed")
        .count();
    Some((done, plan.len()))
}

/// The sessions as the Mini window lists them: needs you, then working, then idle and ended.
/// Sessions with the same status keep the order of the panes.
pub fn rows(panes: &[Pane]) -> Vec<Row> {
    let mut rows: Vec<Row> = panes
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mine.snooze.is_none())
        .map(|(pane, p)| Row {
            pane,
            title: p.name.clone(),
            kind: p.kind,
            pill: pill_for(p),
            progress: None,
            changes: None,
        })
        .collect();
    rows.sort_by_key(|row| row.pill.rank());
    rows
}

/// The Mini rows that are not hidden for this supervisor run.
pub fn visible_rows(panes: &[Pane], hidden: &std::collections::HashSet<u64>) -> Vec<Row> {
    rows(panes)
        .into_iter()
        .filter(|row| {
            panes
                .get(row.pane)
                .is_some_and(|pane| !hidden.contains(&pane.snapshot.session.0))
        })
        .collect()
}

/// How many sessions wait for the user.
pub fn waiting(rows: &[Row]) -> usize {
    rows.iter().filter(|row| row.pill == Pill::NeedsYou).count()
}

/// The line under the Mini window's title: how many sessions, and how many need you.
pub fn summary(rows: &[Row]) -> String {
    let total = rows.len();
    let needs = waiting(rows);
    let sessions = match total {
        0 => "No sessions".to_string(),
        1 => "1 session".to_string(),
        n => format!("{n} sessions"),
    };
    match needs {
        0 => sessions,
        n => format!("{sessions}, {n} needs you"),
    }
}

/// The settings a new Mini window opens with: the saved place and size, or the default size at
/// the window manager's choice of place. It stays on top and out of the taskbar, as Dawsha 1's does.
pub fn window_settings(saved: Option<MiniBounds>, folded: bool) -> window::Settings {
    let (size, position) = match saved {
        Some(b) => (
            shown_size(Size::new(b.width, b.height), folded),
            window::Position::Specific(Point::new(b.x, b.y)),
        ),
        None => (shown_size(DEFAULT_SIZE, folded), window::Position::Default),
    };
    let (least, most) = size_limits(folded);
    window::Settings {
        size,
        position,
        min_size: Some(least),
        max_size: Some(most),
        decorations: false,
        level: window::Level::AlwaysOnTop,
        exit_on_close_request: false,
        #[cfg(windows)]
        platform_specific: window::settings::PlatformSpecific {
            skip_taskbar: true,
            ..Default::default()
        },
        ..window::Settings::default()
    }
}

/// The smallest and largest the window may be. Folded, only its width changes.
pub fn size_limits(folded: bool) -> (Size, Size) {
    if folded {
        (
            Size::new(MIN_SIZE.width, FOLDED_HEIGHT),
            Size::new(MAX_SIZE.width, FOLDED_HEIGHT),
        )
    } else {
        (MIN_SIZE, MAX_SIZE)
    }
}

/// The window's size for a saved one: folded, it is as high as its header.
pub fn shown_size(saved: Size, folded: bool) -> Size {
    let open = clamp_size(saved);
    if folded {
        Size::new(open.width, FOLDED_HEIGHT)
    } else {
        open
    }
}

/// The height to keep after a resize: the one to unfold to stays while the window is folded.
pub fn kept_height(kept: f32, resized: f32, folded: bool) -> f32 {
    if folded || resized < MIN_SIZE.height {
        kept
    } else {
        resized
    }
}

/// The saved place for a window that was just moved or resized.
pub fn bounds_of(position: Point, size: Size) -> MiniBounds {
    MiniBounds {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    }
}

/// A size kept within the Mini window's limits.
fn clamp_size(size: Size) -> Size {
    Size::new(
        size.width.clamp(MIN_SIZE.width, MAX_SIZE.width),
        size.height.clamp(MIN_SIZE.height, MAX_SIZE.height),
    )
}
