//! The code editor surface: one widget over an [`EditorDocument`] that draws only the lines on screen.
//!
//! Marks: a job hands over [`Marks`] and draws nothing itself. `lines` holds the gutter signs of a line (breakpoint, current
//! debug line, test run icon, agent letter, change bar, coverage); `ranges` holds decorations over character offsets (error,
//! warning and info underlines, find match, occurrence, bracket pair), each with an optional hover text. A press on a sign
//! comes back as [`Event::Gutter`] with its [`Part`].

mod around;
mod document_view;
mod draw;
mod gutter;
mod paint;
mod rows;
mod scrolling;
mod view_state;
mod widget;

use iced::Point;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

pub use document_view::{CaretAt, DocumentView};
pub use rows::{follow, RowMap};
pub use view_state::{Matches, MATCH_LIMIT};
pub use widget::{code_editor, CodeEditor, EMBED_INSET};

/// The sign of a breakpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Breakpoint {
    On,
    Off,
    Conditional,
}

/// The state shown by a test's run icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestMark {
    NotRun,
    Running,
    Passed,
    Failed,
    Skipped,
}

/// What a change bar says happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Edited,
    /// Lines were taken out just above this one.
    Removed,
}

/// Whether a test run went through a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    Hit,
    Partial,
    Miss,
}

/// The session that wrote a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSign {
    pub letter: String,
    pub who: String,
}

/// The gutter signs of one line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineMarks {
    pub breakpoint: Option<Breakpoint>,
    pub current: bool,
    pub test: Option<TestMark>,
    pub agent: Option<AgentSign>,
    pub change: Option<Change>,
}

/// How a range is decorated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decoration {
    Error,
    Warning,
    Info,
    Find,
    Occurrence,
    Bracket,
}

/// A decorated range of character offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeMark {
    pub range: Range<usize>,
    pub kind: Decoration,
    pub hover: Option<String>,
}

/// Everything another part of the app marks on a document. Lines count from zero.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    pub lines: BTreeMap<usize, LineMarks>,
    /// Shared, because a file has as many as it has lines.
    pub coverage: Arc<BTreeMap<usize, Coverage>>,
    pub ranges: Vec<RangeMark>,
}

impl Marks {
    /// The signs of a line, added when it had none.
    pub fn line(&mut self, line: usize) -> &mut LineMarks {
        self.lines.entry(line).or_default()
    }
}

/// The part of the gutter a press landed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Breakpoint,
    /// A breakpoint's menu: a right press in the gutter, or a shift press on its mark.
    Menu,
    Test,
    Change,
    Number,
}

/// What the pointer did on the editor. Offsets are characters; points are the window's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Press {
        offset: usize,
        clicks: u8,
    },
    Drag {
        offset: usize,
    },
    Release,
    Blur,
    /// An input method composed text; take it with [`DocumentView::take_composed`].
    Composed,
    Hover {
        offset: usize,
    },
    Gutter {
        line: usize,
        part: Part,
        at: Point,
    },
    Context {
        offset: usize,
        at: Point,
    },
    /// The block under this line was folded from the gutter.
    Folded {
        line: usize,
    },
}

/// The editor's own background, for what is one surface with it.
pub fn fill(dark: bool) -> iced::Color {
    paint::rgb(dawsha_editor::editor_colors(dark).background)
}

/// A control floating over code, on the editor's colour so the text under it does not show through.
pub fn code_plate<'a, M: 'a>(content: iced::Element<'a, M>, dark: bool) -> iced::Element<'a, M> {
    let fill = fill(dark);
    iced::widget::container(content)
        .style(move |_| iced::widget::container::Style {
            background: Some(fill.into()),
            border: iced::border::rounded(crate::ui::tokens::R_CONTROL),
            ..iced::widget::container::Style::default()
        })
        .into()
}
