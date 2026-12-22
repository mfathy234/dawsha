//! The board's columns and its words (Electron's `shared/board.ts`).

use crate::frame::model::State;

/// A column of the sessions board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    /// Waiting for the person.
    Needs,
    /// Working.
    Working,
    /// Finished and not yet looked at.
    Done,
    /// Looked at, idle or ended.
    Reviewed,
}

impl Column {
    /// Every column, in Electron's order.
    pub const ALL: [Self; 4] = [Self::Needs, Self::Working, Self::Done, Self::Reviewed];

    /// The heading.
    pub fn label(self) -> &'static str {
        match self {
            Self::Needs => "Needs you",
            Self::Working => "Working",
            Self::Done => "Done, to review",
            Self::Reviewed => "Reviewed",
        }
    }

    /// The empty column's title and hint.
    pub fn empty(self) -> (&'static str, &'static str) {
        match self {
            Self::Needs => (
                "Nothing waiting on you.",
                "Sessions that ask for permission or an answer show up here.",
            ),
            Self::Working => (
                "No session is working.",
                "Start a session and it moves here while it runs.",
            ),
            Self::Done => (
                "Nothing to review.",
                "Finished sessions wait here until you have looked at them.",
            ),
            Self::Reviewed => (
                "Reviewed sessions land here.",
                "Drag a session here once you have reviewed it.",
            ),
        }
    }
}

/// The column a session in this state belongs to.
pub fn column(state: State) -> Column {
    match state {
        State::Needs => Column::Needs,
        State::Working => Column::Working,
        State::Done => Column::Done,
        State::Idle | State::Exited => Column::Reviewed,
    }
}

/// Time in a state as Electron writes it: nothing under a minute, then `3m`, `5h`, `2d`.
pub fn age(secs: u64) -> String {
    let minutes = secs / 60;
    match minutes {
        0 => String::new(),
        1..60 => format!("{minutes}m"),
        _ if minutes < 48 * 60 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / (24 * 60)),
    }
}
