//! The waiting parts of `dawsha agent`, as steps the window takes while it keeps drawing: wait for a state, see a prompt
//! start, see a new agent become ready.

use super::args::Until;
use super::reply::{err, ok};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const WAIT_DEFAULT_MS: u64 = 300_000;
const PROMPT_START: Duration = Duration::from_secs(5);

/// What a session is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadState {
    Working,
    Needs,
    Done,
    Idle,
    Exited,
    Gone,
}

impl ReadState {
    /// The word scripts read.
    pub fn word(self) -> &'static str {
        match self {
            ReadState::Working => "working",
            ReadState::Needs => "needs",
            ReadState::Done => "done",
            ReadState::Idle => "idle",
            ReadState::Exited => "exited",
            ReadState::Gone => "gone",
        }
    }
}

/// A wait for a state. Idle and done both mean the agent finished its turn.
#[derive(Debug, Clone, Copy)]
pub struct WaitFlow {
    until: Until,
    deadline: Instant,
    limit_ms: u64,
}

impl WaitFlow {
    /// Starts the wait now.
    pub fn new(until: Until, timeout_ms: Option<u64>, now: Instant) -> Self {
        let limit_ms = timeout_ms.unwrap_or(WAIT_DEFAULT_MS);
        Self {
            until,
            deadline: now + Duration::from_millis(limit_ms),
            limit_ms,
        }
    }

    /// The answer, once there is one.
    pub fn step(&self, state: ReadState, now: Instant) -> Option<Value> {
        let done = || ok(json!({ "state": state.word() }));
        if state == ReadState::Gone {
            return Some(err("not_found", "That session is gone."));
        }
        let reached = match self.until {
            Until::Blocked => state == ReadState::Needs,
            Until::Idle | Until::Done => matches!(state, ReadState::Idle | ReadState::Done),
        };
        if reached {
            return Some(done());
        }
        if state == ReadState::Exited {
            return Some(err("agent_exited", "That session has exited."));
        }
        if self.until != Until::Blocked && state == ReadState::Needs {
            return Some(done());
        }
        let stuck = if state == ReadState::Needs {
            "waiting for approval"
        } else {
            state.word()
        };
        (now >= self.deadline).then(|| {
            err(
                "timeout",
                format!(
                    "Still {stuck} after {} s. Read the screen with dawsha agent read before you retry.",
                    (self.limit_ms + 500) / 1000
                ),
            )
        })
    }
}

/// How a sent prompt was taken.
#[derive(Debug, Clone, PartialEq)]
pub enum Started {
    Yes(ReadState),
    No(Value),
}

/// The five seconds a prompt has to start the agent.
#[derive(Debug, Clone, Copy)]
pub struct StartedFlow {
    deadline: Instant,
}

impl StartedFlow {
    /// Starts counting when Enter was pressed.
    pub fn new(now: Instant) -> Self {
        Self {
            deadline: now + PROMPT_START,
        }
    }

    /// The outcome, once there is one.
    pub fn step(&self, state: ReadState, now: Instant) -> Option<Started> {
        match state {
            ReadState::Working | ReadState::Needs => Some(Started::Yes(state)),
            ReadState::Gone => Some(Started::No(err("not_found", "That session is gone."))),
            ReadState::Exited => Some(Started::No(err("agent_exited", "That session exited."))),
            _ => (now >= self.deadline).then(|| {
                Started::No(err(
                    "agent_prompt_stalled",
                    "The agent did not start working within 5 s. Read the screen with dawsha agent read before you retry.",
                ))
            }),
        }
    }
}

/// What a starting pane shows.
#[derive(Debug, Clone)]
pub struct Reading {
    pub state: ReadState,
    pub tail: String,
    pub running: bool,
}

/// True when the screen shows the agent's input box, so typed text reaches the agent and not its start-up.
pub fn agent_ready(tail: &str) -> bool {
    let footer = tail.to_lowercase();
    let footers = [
        "shift+tab",
        "context left",
        "esc to interrupt",
        "ctrl+c to exit",
        "ctrl+c to quit",
        "? for shortcuts",
    ];
    footers.iter().any(|words| footer.contains(words)) || tail.lines().any(prompt_line)
}

/// A prompt mark at the start of a row, not one that begins a numbered menu row.
fn prompt_line(line: &str) -> bool {
    let line = line.trim_start_matches(|c: char| c.is_whitespace() || "│┃|".contains(c));
    let mut chars = line.chars();
    if !chars.next().is_some_and(|c| ">❯›".contains(c)) {
        return false;
    }
    let rest = chars.as_str().trim_start();
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let numbered = after.len() < rest.len()
        && after
            .strip_prefix(['.', ')'])
            .is_some_and(|tail| tail.starts_with(char::is_whitespace));
    !numbered
}

/// The answer for a pane an agent opened, once there is one.
pub fn ready_step(
    id: &str,
    reading: &Reading,
    has_prompt: bool,
    deadline: Instant,
    now: Instant,
) -> Option<Value> {
    let fail = |why: String| Some(err("agent_not_ready", why));
    match reading.state {
        ReadState::Gone | ReadState::Exited => {
            return fail(format!("The agent in pane {id} exited while starting."))
        }
        ReadState::Needs => {
            return fail(format!(
            "The agent in pane {id} is blocked at startup and waits for the person to answer it."
        ))
        }
        _ => {}
    }
    let working = reading.state == ReadState::Working && has_prompt;
    if reading.running && (working || agent_ready(&reading.tail)) {
        return Some(ok(json!({ "id": id })));
    }
    if now >= deadline {
        return fail(format!("The agent in pane {id} was not ready after 30 s."));
    }
    None
}
