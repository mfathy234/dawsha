//! What the chat's reply cards hold between frames: open diffs, the commit box, the checks and the check picker.

use crate::turn_cards::{DiffRow, TurnSummary};
use dawsha_core::ids::SessionId;
use dawsha_turns::checkpoint_store::CheckpointStore;
use dawsha_turns::checks::{CheckResult, CheckRunUpdate};
use dawsha_turns::runner::TurnChecksRunner;
use iced::widget::text_editor;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

/// A card: the session and the user message the reply answers.
pub type CardKey = (SessionId, String);

/// One file's diff on a card.
#[derive(Debug, Clone)]
pub enum Diff {
    /// Being read.
    Loading,
    /// Why it cannot be shown.
    Failed(String),
    /// The rows, and whether a long diff is opened in full.
    Ready {
        rows: Vec<DiffRow>,
        changed_since: bool,
        open: bool,
    },
}

/// One file in the commit box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitFile {
    /// The repository path.
    pub path: String,
    /// Saved again since the reply was written.
    pub other: bool,
    /// Goes into the commit.
    pub ticked: bool,
}

/// The commit box while it is filled in.
#[derive(Debug, Clone)]
pub struct CommitForm {
    pub message: String,
    pub files: Vec<CommitFile>,
    pub branch: String,
    /// Changed files of the folder that the reply did not touch.
    pub others: usize,
    pub busy: bool,
    pub error: Option<String>,
}

/// Where a card's commit stands.
#[derive(Debug, Clone, Default)]
pub enum Commit {
    #[default]
    Closed,
    Loading,
    Editing(CommitForm),
    Done {
        hash: String,
        branch: String,
    },
}

/// The checks of one reply.
#[derive(Debug, Clone, Default)]
pub struct Checks {
    /// The run these results belong to.
    pub run: String,
    pub results: Vec<CheckResult>,
    /// The failures went to the agent from this card.
    pub sent: bool,
}

/// Everything a card shows besides its files.
#[derive(Debug, Default)]
pub struct Card {
    pub open: HashSet<String>,
    pub diffs: HashMap<String, Diff>,
    pub commit: Commit,
    pub checks: Option<Checks>,
}

/// The dialog that picks a project's checks.
#[derive(Debug, Clone)]
pub struct Picker {
    /// The project's id, which the choice is saved under.
    pub project: String,
    pub name: String,
    pub folder: String,
    /// The folder's run commands as id and words; None while they are read.
    pub commands: Option<Vec<(String, String)>>,
    pub picked: HashSet<String>,
    pub auto_send: bool,
}

/// What the chat last saw of the agent, to tell a reply that has just finished.
#[derive(Debug, Default)]
pub struct Watched {
    pub session: Option<SessionId>,
    pub known: HashSet<String>,
    pub working: bool,
    /// The newest user message seen and when, in Unix milliseconds.
    pub asked: Option<(String, u64)>,
}

/// The check runner and the channel its progress arrives on.
pub struct Runner {
    pub runner: Arc<TurnChecksRunner>,
    pub updates: Receiver<CheckRunUpdate>,
}

/// A restore that waits for its confirmation, or runs.
#[derive(Debug, Clone)]
pub struct RestoreAsk {
    pub session: SessionId,
    pub folder: String,
    pub agent: String,
    pub reference: String,
    pub paths: Vec<String>,
    pub title: String,
    pub body: String,
    pub button: String,
    pub put: Vec<crate::app::turns::Row>,
    pub kept: Vec<crate::app::turns::Row>,
    pub then: Then,
}

/// What follows a restore.
#[derive(Debug, Clone)]
pub enum Then {
    Rewind {
        message: String,
        at: Option<i64>,
        kept: usize,
    },
    Redo,
    Undo,
    UndoRedo,
    /// Send the edited text.
    Send(String),
}

/// A rewind that was just done.
#[derive(Debug, Clone)]
pub struct Mark {
    pub session: SessionId,
    pub message: String,
    pub at: Option<i64>,
    pub paths: Vec<String>,
    pub before_undo: Option<String>,
}

/// A message being edited in place.
#[derive(Debug)]
pub struct Edit {
    pub session: SessionId,
    pub message: String,
    pub content: text_editor::Content,
    /// The files the send puts back.
    pub paths: Vec<String>,
}

/// The "Try another way" dialog.
#[derive(Debug)]
pub struct TryDialog {
    pub session: SessionId,
    pub message: String,
    pub agent: crate::pane::Kind,
    pub title: String,
    pub heading: String,
    pub number: usize,
    pub at: Option<i64>,
    pub content: text_editor::Content,
    pub bring: bool,
    pub busy: bool,
    pub error: Option<String>,
}

/// A session started with "Try another way".
#[derive(Debug)]
pub struct TriedFrom {
    pub cwd: String,
    pub name: String,
    pub title: String,
    pub at: Option<i64>,
    pub number: usize,
    pub session: Option<SessionId>,
}

/// Rewind, edit, try another way and undo.
#[derive(Debug, Default)]
pub struct Rewind {
    /// The session and message ids last looked up.
    pub listed: Option<(SessionId, Vec<String>)>,
    /// The snapshot of each message that has one.
    pub refs: std::collections::BTreeMap<String, String>,
    pub ask: Option<RestoreAsk>,
    pub busy: bool,
    pub mark: Option<Mark>,
    /// The note after an undo, with the restore that takes it back.
    pub undone: Option<(String, Option<RestoreAsk>)>,
    pub edit: Option<Edit>,
    pub try_again: Option<TryDialog>,
    pub naming: Vec<TriedFrom>,
}

/// The state of the reply cards.
#[derive(Default)]
pub struct Turns {
    /// The cards of each stretch of the chat, by its session and part.
    pub rewind: Rewind,
    pub summaries: HashMap<(SessionId, Option<usize>), Vec<TurnSummary>>,
    pub cards: HashMap<CardKey, Card>,
    /// The reply each session's checks last ran for.
    pub latest_checks: HashMap<SessionId, CardKey>,
    pub store: Arc<Mutex<CheckpointStore>>,
    pub runner: Option<Runner>,
    pub watched: Watched,
    /// Automatic sends of failures in a row.
    pub streak: usize,
    /// The tool rows opened to their output.
    pub open_tools: HashSet<String>,
    pub picker: Option<Picker>,
    /// The checks the Checks tab offers for a project with none picked.
    pub offer: Option<crate::app::turns::Offer>,
    /// The card whose push waits for confirmation.
    pub push: Option<CardKey>,
    /// The card whose full check output is shown.
    pub output: Option<CardKey>,
    /// What the agents tried in the app.
    pub tries: crate::tried::Tries,
    /// The session whose conversation is about to be cleared.
    pub clear: Option<SessionId>,
}

impl std::fmt::Debug for Turns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Turns")
            .field("cards", &self.cards.len())
            .finish_non_exhaustive()
    }
}

impl Turns {
    /// The summary of one card.
    pub fn summary(&self, key: &CardKey) -> Option<&TurnSummary> {
        self.summaries
            .iter()
            .filter(|((session, _), _)| *session == key.0)
            .flat_map(|(_, list)| list)
            .find(|summary| summary.key == key.1)
    }
}
