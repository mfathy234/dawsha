//! The pure steps of "when done, then": what a finished turn, a check result and typing do to a rule.

use crate::care::{DoneRule, RulePass};

/// What the agent is told after its checks pass, when the rule asks for a commit.
pub const COMMIT_MESSAGE: &str =
    "The checks passed. Commit your work with a conventional commit message.";
const FAILURE_PREFIX: &str = "These checks failed after your last reply";
const MESSAGE_MAX: usize = 6000;

/// Where a rule's chain stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Running,
    Sent,
}

/// What is remembered about one rule between events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RuleMemory {
    pub phase: Phase,
    /// Failures sent back to the agent in this chain.
    pub sent: u32,
}

/// What can happen to a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleEvent {
    TurnFinished,
    ChecksDone { passed: bool, output: String },
    UserInput,
}

/// What the window then does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleAction {
    None,
    Run,
    Send(String),
    Commit,
    Notify,
    /// The chain ended; `limit` is true when the tries ran out.
    Stop {
        limit: bool,
    },
}

/// One step of "when done, then": a finished turn runs the commands; a failure goes back up to `tries` times; any
/// input from the owner ends the chain.
pub fn step_rule(
    rule: &DoneRule,
    memory: RuleMemory,
    event: RuleEvent,
) -> (RuleMemory, RuleAction) {
    let idle = RuleMemory::default();
    match event {
        RuleEvent::UserInput if memory == idle => (idle, RuleAction::None),
        RuleEvent::UserInput => (idle, RuleAction::Stop { limit: false }),
        RuleEvent::TurnFinished if memory.phase == Phase::Running => (memory, RuleAction::None),
        RuleEvent::TurnFinished => {
            let next = RuleMemory {
                phase: Phase::Running,
                ..memory
            };
            (next, RuleAction::Run)
        }
        RuleEvent::ChecksDone { .. } if memory.phase != Phase::Running => {
            (memory, RuleAction::None)
        }
        RuleEvent::ChecksDone { passed: true, .. } => {
            let action = match rule.on_pass {
                RulePass::Commit => RuleAction::Commit,
                RulePass::Notify => RuleAction::Notify,
                RulePass::Nothing => RuleAction::None,
            };
            (idle, action)
        }
        RuleEvent::ChecksDone { .. } if memory.sent >= rule.tries => {
            (idle, RuleAction::Stop { limit: true })
        }
        RuleEvent::ChecksDone { output, .. } => {
            let next = RuleMemory {
                phase: Phase::Sent,
                sent: memory.sent + 1,
            };
            (next, RuleAction::Send(failure_message(&output)))
        }
    }
}

/// The message that carries a failing run back to the agent.
pub fn failure_message(output: &str) -> String {
    format!("{FAILURE_PREFIX}. Fix them:\n\n{}", output.trim())
        .chars()
        .take(MESSAGE_MAX)
        .collect()
}

/// The quiet line in the pane footer for a pane with a rule.
pub fn rule_footer(memory: RuleMemory, rule: &DoneRule) -> String {
    match memory.phase {
        Phase::Running => "Running checks…".into(),
        Phase::Sent => format!("Sent the failure back, {} of {}", memory.sent, rule.tries),
        Phase::Idle => "When done: checks on".into(),
    }
}
