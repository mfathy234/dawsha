//! What a person can ask for in the window or on the phone. The screens send these; the engine carries them out.

use crate::model::{Agent, When};
use serde::{Deserialize, Serialize};

/// The answers of the start dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub project: String,
    pub goal: String,
    pub planner: Agent,
    pub small: Agent,
    pub hard: Agent,
    /// The names of the checks that must pass after every task.
    pub checks: Vec<String>,
    pub when: When,
    pub ask: bool,
    #[serde(default)]
    pub steps: crate::factory::Steps,
}

/// One thing the person asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Start planning. Nothing but the Orchestrator's own session starts.
    Start(Setup),
    /// Agree to the plan as it is shown.
    Approve {
        run: String,
        /// [`crate::plan::revision`] of the run as the person saw it.
        revision: u64,
    },
    /// Give one task to another agent, before it starts or when it goes back.
    SetAgent {
        run: String,
        task: String,
        agent: Agent,
    },
    /// Tell the Orchestrator something, such as a change to the plan.
    Tell {
        run: String,
        text: String,
    },
    /// Answer a question that waits for the person; `remember` makes it a project rule.
    Answer {
        run: String,
        question: String,
        answer: String,
        allowed: Option<bool>,
        remember: bool,
    },
    Pause {
        run: String,
    },
    Resume {
        run: String,
    },
    /// Stop one task. Asked for confirmation before it is sent.
    StopTask {
        run: String,
        task: String,
    },
    /// Do a failed or stopped task again.
    Retry {
        run: String,
        task: String,
    },
    /// End the run. Asked for confirmation before it is sent. Worktrees and branches stay.
    Stop {
        run: String,
    },
    /// Take a finished run off the list. Its branches stay.
    Dismiss {
        run: String,
    },
    /// Take a clean-up into the run's branch, or leave it out.
    Weed {
        run: String,
        weed: String,
        keep: bool,
    },
    AddRule {
        project: String,
        text: String,
    },
    RemoveRule {
        project: String,
        text: String,
    },
}
