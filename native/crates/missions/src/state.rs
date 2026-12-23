//! The persisted shape of a mission: its plan, status and per-task progress, plus the claim a running worker holds.

use serde::{Deserialize, Serialize};

use crate::model::{MissionTask, Plan, VerifyStatus, Worker};

/// Whether a claim is the author's implementation or an independent review of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Work,
    Review,
}

/// Where a mission is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MissionStatus {
    Draft,
    Running,
    Paused,
    Complete,
    /// Ended by the person. Final: nothing resumes it.
    Aborted,
}

/// Where a task is: waiting, waiting for review, done, or failed for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    Queued,
    Review,
    Done,
    Failed,
}

/// A worker's hold on a task. The token ties the hold to the running attempt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Claim {
    pub token: String,
    pub task: MissionTask,
    pub worker: Worker,
    pub phase: Phase,
}

/// One task's progress through the flow board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub id: String,
    pub attempts: i64,
    pub state: TaskState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<Worker>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<Claim>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_status: Option<VerifyStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_at: Option<i64>,
}

impl Progress {
    /// A task that has not started, with no evidence yet.
    pub fn queued(id: &str) -> Self {
        Progress {
            id: id.into(),
            attempts: 0,
            state: TaskState::Queued,
            author: None,
            claim: None,
            next: None,
            checkpoint: None,
            summary: None,
            feedback: None,
            branch: None,
            previous: None,
            verify_status: None,
            verify_output: None,
            merged_at: None,
        }
    }
}

/// A mission as stored: the approved plan, its status and each task's progress, in plan order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mission {
    pub id: String,
    pub revision: i64,
    pub plan: Plan,
    pub status: MissionStatus,
    pub progress: Vec<Progress>,
}

impl Mission {
    /// Finds the progress row whose live claim carries this token.
    pub fn owner_mut(&mut self, token: &str) -> Option<&mut Progress> {
        self.progress
            .iter_mut()
            .find(|p| p.claim.as_ref().is_some_and(|c| c.token == token))
    }
}
