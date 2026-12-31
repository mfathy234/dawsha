//! The sidebar's list as rows of known height, so only the rows in view are built.

use super::model::{Entry, Session, State, Zones};
use std::collections::HashSet;

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// "Needs you" and how many.
    NeedsHead(usize),
    /// A waiting session, listed above its project.
    Waiting(usize),
    /// "Projects" and the sort button.
    Head,
    /// A project.
    Project {
        /// The project's id.
        id: String,
        /// A one-line row of the "No sessions" group.
        quiet: bool,
    },
    /// "Folder not found" and Locate.
    Missing(String),
    /// A session under its project; `dimmed` when it is listed under "Needs you" too.
    Session {
        /// Index into the session list.
        at: usize,
        /// Whether it is listed above.
        dimmed: bool,
    },
    /// "No sessions. Start one".
    NoSessions(String),
    /// "Not open" and how many, above the quiet projects.
    QuietLabel(usize),
    /// Nothing matches, or there is no project.
    Empty,
    /// "2 projects without sessions hidden. Show".
    Hidden(usize),
    /// "Pinned" and how many.
    PinnedHead(usize),
    /// A pinned session, listed above its project.
    Pinned(usize),
    /// "2 closed" under a project.
    Closed(String),
    /// "Snoozed (2)", which opens the list.
    SnoozedHead(usize),
    /// A project's finished sessions, folded by default.
    FinishedHead {
        /// The project id.
        id: String,
        /// The sessions in the group.
        count: usize,
    },
    /// A session under its project's Finished head.
    Finished(usize),
    /// A snoozed session and Wake.
    Snoozed(usize),
    /// A project's Orchestrator.
    Run(String),
    /// One of its tasks that runs or needs a look.
    RunTask(String, String),
}

/// The space under each row.
pub const GAP: f32 = 2.0;

impl Row {
    /// The row's height, without the gap.
    pub fn height(&self) -> f32 {
        crate::ui::paper::list_row(self.printed(), GAP)
    }

    fn printed(&self) -> f32 {
        match self {
            Row::NeedsHead(_) | Row::PinnedHead(_) | Row::Head => 34.0,
            Row::FinishedHead { .. } => 28.0,
            Row::Waiting(_) | Row::Pinned(_) | Row::Session { .. } | Row::Finished(_) => 52.0,
            Row::Run(_) | Row::RunTask(..) => 52.0,
            Row::SnoozedHead(_) => 28.0,
            Row::Closed(_) => 24.0,
            Row::Snoozed(_) => 32.0,
            Row::Project { quiet: false, .. } => 32.0,
            Row::Project { quiet: true, .. } => 30.0,
            Row::Missing(_) => 32.0,
            Row::NoSessions(_) | Row::Hidden(_) => 28.0,
            // On ruled lines a line is left free over it.
            Row::QuietLabel(_) => crate::ui::paper::or(60.0, 38.0),
            Row::Empty => 108.0,
        }
    }
}

/// What the list is built from.
pub struct Input<'a> {
    /// The zones of projects.
    pub zones: &'a Zones,
    /// The open sessions.
    pub sessions: &'a [Session],
    /// The folded project ids.
    pub folded: &'a [String],
    /// Quiet projects the user opened.
    pub open_quiet: &'a HashSet<String>,
    /// Projects whose folder is gone.
    pub missing: &'a HashSet<String>,
    /// Whether a filter is typed.
    pub filtering: bool,
    /// Whether there is any project at all.
    pub any_project: bool,
}

/// The rows from top to bottom.
pub fn rows(input: &Input<'_>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut waiting: Vec<usize> = (0..input.sessions.len())
        .filter(|&at| input.sessions[at].state == State::Needs)
        .collect();
    waiting.sort_by_key(|&at| std::cmp::Reverse(input.sessions[at].at));
    if !waiting.is_empty() {
        rows.push(Row::NeedsHead(waiting.len()));
        rows.extend(waiting.into_iter().map(Row::Waiting));
    }
    if input.any_project {
        rows.push(Row::Head);
    }
    let zones = input.zones;
    for entry in zones.active.iter().chain(&zones.pinned) {
        project_rows(&mut rows, input, entry, false);
    }
    if !zones.quiet.is_empty() {
        rows.push(Row::QuietLabel(zones.quiet.len()));
        for entry in &zones.quiet {
            project_rows(&mut rows, input, entry, true);
        }
    }
    if zones.active.is_empty() && zones.pinned.is_empty() && zones.quiet.is_empty() {
        rows.push(Row::Empty);
    } else if zones.hidden > 0 {
        rows.push(Row::Hidden(zones.hidden));
    }
    rows
}

fn project_rows(rows: &mut Vec<Row>, input: &Input<'_>, entry: &Entry, quiet: bool) {
    let id = &entry.project.id;
    let compact = quiet && !input.open_quiet.contains(id);
    rows.push(Row::Project {
        id: id.clone(),
        quiet: compact,
    });
    if input.missing.contains(id) {
        rows.push(Row::Missing(id.clone()));
    }
    let folded = if quiet {
        compact
    } else {
        !input.filtering && input.folded.contains(id)
    };
    if folded {
        return;
    }
    if entry.sessions.is_empty() {
        rows.push(Row::NoSessions(id.clone()));
    }
    for &at in &entry.sessions {
        let dimmed = input.sessions[at].state == State::Needs;
        rows.push(Row::Session { at, dimmed });
    }
}

/// The rows to build for a view `viewport` pixels high scrolled to `offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    /// The first row built.
    pub start: usize,
    /// One past the last row built.
    pub end: usize,
    /// The space standing for the rows above.
    pub above: f32,
    /// The space standing for the rows below.
    pub below: f32,
}

/// Rows built beyond each edge of the view.
const OVERSCAN: f32 = 200.0;

/// The window of `rows` in view. An offset past the end, left from a longer list, is pulled back.
pub fn visible(rows: &[Row], offset: f32, viewport: f32) -> Window {
    let total: f32 = rows.iter().map(|r| r.height() + GAP).sum();
    let offset = offset.min(total - viewport).max(0.0);
    let (top, bottom) = (offset - OVERSCAN, offset + viewport + OVERSCAN);
    let mut window = Window {
        start: rows.len(),
        end: rows.len(),
        above: total,
        below: 0.0,
    };
    let mut y = 0.0;
    for (at, row) in rows.iter().enumerate() {
        let next = y + row.height() + GAP;
        if window.start == rows.len() && next > top {
            window.start = at;
            window.above = y;
        }
        if y >= bottom {
            window.end = at;
            window.below = total - y;
            break;
        }
        y = next;
    }
    window
}

/// How far down the list row `at` starts.
pub fn offset_of(rows: &[Row], at: usize) -> f32 {
    rows.iter().take(at).map(|r| r.height() + GAP).sum()
}
