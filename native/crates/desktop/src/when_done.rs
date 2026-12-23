//! The pure steps of "when done, then": what a finished turn, a check result and typing do to a rule.

use serde_json::{json, Value};

/// The most times a failure may go back to the agent in a row.
pub const RULE_TRIES_MAX: u32 = 10;
pub const RULE_TRIES_DEFAULT: u32 = 3;
const RULE_COMMANDS_MAX: usize = 8;

/// What happens after the checks pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RulePass {
    #[default]
    Nothing,
    Commit,
    Notify,
}

impl RulePass {
    /// The saved word.
    pub fn id(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Commit => "commit",
            Self::Notify => "notify",
        }
    }

    /// The choice saved as `id`; anything else does nothing.
    pub fn from_id(id: &str) -> Self {
        match id {
            "commit" => Self::Commit,
            "notify" => Self::Notify,
            _ => Self::Nothing,
        }
    }
}

/// "When done, run these": the project's commands after each finished turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoneRule {
    pub command_ids: Vec<String>,
    /// How many times a failure may go back to the agent in a row.
    pub tries: u32,
    pub on_pass: RulePass,
}

/// The rule saved in `value`; None when it names no usable command.
pub fn read_rule(value: &Value) -> Option<DoneRule> {
    let mut command_ids: Vec<String> = Vec::new();
    for id in value["commandIds"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
    {
        let fine = !id.is_empty() && id.len() <= 512 && !id.contains('\0');
        if fine && command_ids.len() < RULE_COMMANDS_MAX && !command_ids.iter().any(|c| c == id) {
            command_ids.push(id.to_string());
        }
    }
    if command_ids.is_empty() {
        return None;
    }
    let tries = value["tries"].as_u64().map_or(RULE_TRIES_DEFAULT, |tries| {
        u32::try_from(tries).map_or(RULE_TRIES_MAX, |tries| tries.min(RULE_TRIES_MAX))
    });
    Some(DoneRule {
        command_ids,
        tries,
        on_pass: RulePass::from_id(value["onPass"].as_str().unwrap_or_default()),
    })
}

/// The rule in the shape the settings file keeps it.
pub fn rule_json(rule: &DoneRule) -> Value {
    json!({
        "commandIds": rule.command_ids,
        "tries": rule.tries,
        "onPass": rule.on_pass.id(),
    })
}

/// Whether terminal input is a focus or mouse report, which is not the person typing.
pub fn is_report(bytes: &[u8]) -> bool {
    bytes == b"\x1b[I"
        || bytes == b"\x1b[O"
        || bytes.starts_with(b"\x1b[<")
        || bytes.starts_with(b"\x1b[M")
}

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
    /// The commit was asked for; the turn that answers ends the chain.
    Committing,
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
        RuleEvent::TurnFinished if memory.phase == Phase::Committing => (idle, RuleAction::None),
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
        RuleEvent::ChecksDone { passed: true, .. } => match rule.on_pass {
            RulePass::Commit => {
                let next = RuleMemory {
                    phase: Phase::Committing,
                    ..idle
                };
                (next, RuleAction::Commit)
            }
            RulePass::Notify => (idle, RuleAction::Notify),
            RulePass::Nothing => (idle, RuleAction::None),
        },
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
        Phase::Committing => "Asked for a commit".into(),
        Phase::Idle => "When done: checks on".into(),
    }
}
