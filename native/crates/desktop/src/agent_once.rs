//! One read-only question to an agent, run without opening a window.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The agent and conversation used for one question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub kind: crate::pane::Kind,
    pub program: String,
    pub args: Vec<String>,
    pub folder: String,
    pub claude_home: Option<String>,
    pub prompt: String,
    pub limit: Duration,
}

/// The answer returned by one agent process.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub text: String,
    pub session_id: Option<String>,
    pub cost: Option<f64>,
}

/// The reason returned when the caller cancels a question.
pub const CANCELLED: &str = "The question was cancelled.";

/// Asks one question and waits for the agent to finish.
pub fn ask(_question: &Question, _cancel: &AtomicBool) -> Result<Answer, String> {
    Err("The agent question runner is not ready.".into())
}