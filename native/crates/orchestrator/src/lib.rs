//! The Orchestrator: one goal per project, split into tasks that real agent sessions do in their own worktrees.
//!
//! Everything here is plain data and pure rules; the desktop app starts the sessions, runs the checks and draws the screens.

pub mod action;
pub mod model;

pub use action::{Action, Setup};
pub use model::{
    Agent, AnsweredBy, Check, Decision, Question, Report, Run, RunState, Size, Step, Task,
    TaskState, When, MAX_AT_ONCE,
};
