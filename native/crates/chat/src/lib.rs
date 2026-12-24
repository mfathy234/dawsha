//! Data helpers for chat transcripts, slash commands, to-do state, and images.

mod agy;
pub mod bounds;
mod claude;
mod codex;
pub mod commands;
pub mod diff;
pub mod follow;
pub mod images;
pub mod markdown;
mod reader;
mod rows;
mod shell;
pub mod todo;
mod tools;
pub mod transcript;

/// A plain chat turn extracted from an agent log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Turn {
    /// The log's id of a message the user wrote; empty for everything else.
    pub id: String,
    /// When the log says a message was written, in Unix milliseconds.
    pub at: Option<i64>,
    /// The call behind a tool row, when the log names one.
    pub tool: Option<Box<ToolCall>>,
    /// Role of the writer: user, assistant, tool, or notice for a quiet row the app words itself.
    pub role: String,
    /// Visible text for this turn.
    pub text: String,
    /// Text kept folded under a notice, such as the summary a compaction left.
    pub detail: String,
    /// Inline image bytes recorded with this turn, bounded to supported image formats and sizes.
    pub image_data: Vec<std::sync::Arc<[u8]>>,
    /// Image files named by agent log events; the desktop checks these paths before reading.
    pub image_paths: Vec<std::path::PathBuf>,
    /// Readable reasons a named image could not be shown.
    pub image_errors: Vec<String>,
    /// The message was longer than the thread keeps.
    pub truncated: bool,
    /// What kind of quiet row a notice is, when it is more than a plain one.
    pub notice: Option<NoticeKind>,
}

/// A notice the log itself marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// The agent's service returned an error.
    Error,
    /// The usage limit stopped the agent.
    Limit {
        /// When it resets, in Unix milliseconds, when the log says.
        resets_at: Option<i64>,
    },
}

/// What one tool call did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolCall {
    /// The log's id of the call, which its result names.
    pub id: String,
    /// "Read", "Edited", "Ran" and the like.
    pub verb: String,
    /// What the call touched: a file, a command or a search.
    pub target: String,
    /// What a shell row says instead of the raw command, when that differs.
    pub label: Option<String>,
    /// The label is a description in words, not a command.
    pub described: bool,
    /// "12 passed", "failed" and the like, at the end of the row.
    pub note: Option<String>,
    /// The one file the call touched.
    pub path: Option<String>,
    /// Lines an edit added.
    pub added: u64,
    /// Lines an edit removed.
    pub removed: u64,
    /// The call changed a file, and whether it wrote a new one or removed one.
    pub change: Option<Change>,
    /// What the call printed, cut to a few thousand characters.
    pub output: String,
    /// The lines an edit changed.
    pub diff: Option<diff::ToolDiff>,
    /// The log says the call failed.
    pub failed: bool,
    /// The log holds the call's result.
    pub done: bool,
    /// A checklist, a plan or chosen answers, shown under the call's row.
    pub card: Option<ToolCard>,
}

/// What a call shows under its row without being opened or as its opened body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCard {
    /// A TodoWrite list: each task and its state.
    Todos(Vec<(String, TodoState)>),
    /// The plan an ExitPlanMode call proposes, as Markdown.
    Plan(String),
    /// The questions of an AskUserQuestion call and what was chosen.
    Answers(Vec<(String, String)>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoState {
    Pending,
    Active,
    Done,
}

/// How a call changed its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// An existing file was edited.
    Edit,
    /// A file was written whole.
    Create,
    /// A file was removed.
    Delete,
}
