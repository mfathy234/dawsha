//! The steps after a task's own checks: trying it in the app, trying to break the whole, turning a mistake into a check
//! and small clean-ups. Saved with the run, so a field may be added but never renamed.

use serde::{Deserialize, Serialize};

/// How many times a finished run is given to agents that try to break it.
pub const ROUNDS_MAX: u32 = 3;
/// How many agents try to break it at the same time.
pub const BREAKERS: usize = 2;
/// The most clean-ups of one night.
pub const WEEDS_MAX: usize = 5;
/// The most pictures kept of one task.
pub const SHOTS_MAX: usize = 6;
/// The length of a picture's id.
pub const PICTURE_ID: usize = 20;

/// Whether `id` is one Dawsha made: only such an id ever becomes a file name.
pub fn is_picture(id: &str) -> bool {
    id.len() == PICTURE_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// What a session of the run is there for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// A task of the agreed plan.
    #[default]
    Build,
    /// Mends a finding, inside the files the plan already allows.
    Fix,
    /// Tries to break the finished work. What it changes is thrown away.
    Break,
    /// Makes small clean-ups, each its own commit that waits for the person.
    Weed,
}

/// Where trying a task in the app stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Trying {
    /// Not asked for, or not there yet.
    #[default]
    No,
    /// Its checks passed; the agent opens the app now.
    Now,
    Done,
    /// There was nothing to see, or it could not be opened. The task goes on without a picture.
    Skipped,
}

/// One thing tried in the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub worked: bool,
    #[serde(default)]
    pub note: String,
    /// The id of its picture, see [`is_picture`].
    #[serde(default)]
    pub picture: String,
    #[serde(default)]
    pub at: i64,
}

/// What became of a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Found {
    /// Shown, and waits for its fix to start.
    #[default]
    Open,
    Fixing,
    Fixed,
    /// The agent could not show it happening. Listed, not sent back.
    NotShown,
    /// Still open when the rounds ended or its fix failed; the person sees it with the pull request.
    Left,
}

/// Something an agent did to break the finished work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// What goes wrong, in a sentence or two.
    #[serde(default)]
    pub what: String,
    /// The steps, and what was expected and what came.
    #[serde(default)]
    pub steps: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    #[serde(default)]
    pub state: Found,
    #[serde(default)]
    pub round: u32,
    /// The task whose agent found it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// The plan's task whose work it is about, when the agent named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// The task that mends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    /// The test its fix added, in words: "One stamp per order".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    #[serde(default)]
    pub at: i64,
}

/// What the person did with a clean-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kept {
    #[default]
    Waiting,
    Kept,
    Dropped,
}

/// One small clean-up, as one commit on the weeding branch. The checks passed with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Weed {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub added: u32,
    #[serde(default)]
    pub removed: u32,
    #[serde(default)]
    pub commit: String,
    #[serde(default)]
    pub state: Kept,
}

/// Which of the new steps a run takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Steps {
    /// Try each task in the app and leave a picture.
    pub try_it: bool,
    /// Let other agents try to break it before the person sees it.
    pub break_it: bool,
    /// Weed at night, once the work is done.
    pub weed: bool,
}
