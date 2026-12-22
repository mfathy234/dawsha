//! What the chat's reply cards hold between frames: open diffs, the commit box, the checks and the check picker.

use crate::turn_cards::{DiffRow, TurnSummary};
use dawsha_core::ids::SessionId;
use dawsha_turns::checkpoint_store::CheckpointStore;
use dawsha_turns::checks::{CheckResult, CheckRunUpdate};
use dawsha_turns::runner::TurnChecksRunner;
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

/// The state of the reply cards.
#[derive(Default)]
pub struct Turns {
    /// The cards of each stretch of the chat, by its session and part.
    pub summaries: HashMap<(SessionId, Option<usize>), Vec<TurnSummary>>,
    pub cards: HashMap<CardKey, Card>,
    pub store: Arc<Mutex<CheckpointStore>>,
    pub runner: Option<Runner>,
    pub watched: Watched,
    /// Automatic sends of failures in a row.
    pub streak: usize,
    /// The tool rows opened to their output.
    pub open_tools: HashSet<String>,
    pub picker: Option<Picker>,
    /// The card whose push waits for confirmation.
    pub push: Option<CardKey>,
    /// The card whose full check output is shown.
    pub output: Option<CardKey>,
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
