//! What the Missions window and the agent bridge read from the store: one row per mission with its tasks' progress.

use crate::model::{Plan, VerifyStatus};

/// A dated mission action in the mission's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub at: i64,
    pub action: String,
}

/// One task's progress as shown to the person.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaskView {
    pub state: String,
    pub attempts: i64,
    pub active: bool,
    pub orphaned: bool,
    pub worker: Option<String>,
    pub checkpoint: Option<String>,
    pub branch: Option<String>,
    pub summary: Option<String>,
    pub verify_status: Option<VerifyStatus>,
    pub verify_output: Option<String>,
    pub merged_at: Option<i64>,
}

/// A mission as the window shows it: its plan, status, each task's progress, the newest events and what it waits for.
#[derive(Debug, Clone, PartialEq)]
pub struct MissionView {
    pub id: String,
    pub revision: i64,
    pub status: String,
    pub plan: Plan,
    pub tasks: Vec<TaskView>,
    pub waiting: Option<String>,
    pub events: Vec<Event>,
}
