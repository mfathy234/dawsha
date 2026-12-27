//! A fact, its limits and why something is refused.

use serde::{Deserialize, Serialize};
use std::fmt;

pub const TITLE_MAX: usize = 120;
pub const BODY_MAX: usize = 600;
pub const WHY_MAX: usize = 200;
pub const NOTE_MAX: usize = 200;
pub const QUERY_MAX: usize = 200;
pub const FILES_MAX: usize = 5;
pub const PATH_MAX: usize = 260;
/// Proposals one session may make, unless the person chose another number.
pub const PER_SESSION: usize = 5;
/// Proposals of one project that may wait at once.
pub const WAITING_MAX: usize = 30;
/// Kept facts of one project.
pub const KEPT_MAX: usize = 500;
/// Reports of a wrong or outdated fact one session may make.
pub const REPORTS_PER_SESSION: usize = 3;
pub const CONFIRMS_PER_SESSION: usize = 10;
pub const DAY: i64 = 86_400_000;
/// A kept fact neither confirmed nor found for this long is doubtful.
pub const AGE_DOUBT: i64 = 90 * DAY;
/// A proposal nobody found for this long goes to the bin.
pub const WAITING_AGE: i64 = 30 * DAY;
/// How long the bin holds a fact.
pub const BIN_AGE: i64 = 30 * DAY;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Rule,
    Decision,
    Gotcha,
    Howto,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Rule, Kind::Decision, Kind::Gotcha, Kind::Howto];

    pub fn word(self) -> &'static str {
        match self {
            Kind::Rule => "rule",
            Kind::Decision => "decision",
            Kind::Gotcha => "gotcha",
            Kind::Howto => "howto",
        }
    }

    pub fn parse(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.word() == word)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Waiting,
    Kept,
    Replaced,
    Removed,
}

/// A file a fact depends on, relative to the project, with its content hash when it was saved or confirmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileLink {
    pub path: String,
    pub hash: String,
}

/// Who a fact is from, as the window proved it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// "claude", "codex", "agy" or "you".
    pub agent: String,
    /// The agent's conversation id; empty while it has none.
    pub session: String,
    /// The pane and its start time, which holds before there is a conversation.
    pub pane: String,
    /// The session's title.
    pub title: String,
}

impl Source {
    pub fn person() -> Source {
        Source {
            agent: "you".into(),
            ..Source::default()
        }
    }

    pub fn name(&self) -> &'static str {
        match self.agent.as_str() {
            "claude" => "Claude",
            "codex" => "Codex",
            "agy" => "Antigravity",
            "you" => "the person",
            _ => "an agent",
        }
    }

    /// Whether `other` is the same session: the same conversation or the same running pane.
    pub fn is(&self, other: &Source) -> bool {
        (!self.pane.is_empty() && self.pane == other.pane)
            || (!self.session.is_empty() && self.session == other.session)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    pub id: i64,
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub why: String,
    pub files: Vec<FileLink>,
    pub source: Source,
    pub state: State,
    pub pinned: bool,
    /// Holds a command, an address or a path outside the project: only its own session sees it until it is kept.
    pub runnable: bool,
    pub created_at: i64,
    pub confirmed_at: i64,
    pub found: i64,
    pub found_at: i64,
    /// What an agent reported; only the person clears it.
    pub reported: Option<String>,
    pub replaces: Option<i64>,
    pub removed_at: i64,
}

impl Fact {
    /// The short id people and agents quote.
    pub fn label(&self) -> String {
        label(self.id)
    }
}

pub fn label(id: i64) -> String {
    format!("K{id}")
}

pub fn parse_label(text: &str) -> Option<i64> {
    let digits = text.strip_prefix(['K', 'k']).unwrap_or(text);
    digits.parse().ok().filter(|id| *id > 0)
}

/// The words of a fact as someone gave them, before they are checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub why: String,
    pub files: Vec<String>,
    pub replaces: Option<i64>,
}

impl Draft {
    pub fn new(kind: Kind, title: impl Into<String>) -> Draft {
        Draft {
            kind,
            title: title.into(),
            body: String::new(),
            why: String::new(),
            files: Vec::new(),
            replaces: None,
        }
    }
}

/// Why nothing was saved, in words a person or an agent can act on. It never repeats the refused text.
#[derive(Debug)]
pub enum Error {
    Refused(String),
    Store(rusqlite::Error),
}

impl Error {
    pub(crate) fn refused(words: impl Into<String>) -> Error {
        Error::Refused(words.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Refused(words) => f.write_str(words),
            Error::Store(error) => write!(f, "The facts could not be read or saved: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Error {
        Error::Store(error)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
