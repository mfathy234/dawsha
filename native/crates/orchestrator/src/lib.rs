//! The Orchestrator: one goal per project, split into tasks that real agent sessions do in their own worktrees.
//!
//! Everything here is plain data and pure rules, plus a small store; the desktop app starts the sessions, runs the checks
//! and draws the screens.

pub mod action;
pub mod factory;
pub mod flow;
pub mod ladder;
pub mod model;
pub mod moves;
pub mod night;
pub mod paths;
pub mod plan;
pub mod prompts;
pub mod questions;
pub mod report;
pub mod rules;
pub mod schedule;
pub mod steps;
pub mod store;

pub use action::{Action, Setup};
pub use model::{
    Agent, AnsweredBy, Check, Decision, Question, Report, Run, RunState, Size, Step, Task,
    TaskState, When, MAX_AT_ONCE,
};
