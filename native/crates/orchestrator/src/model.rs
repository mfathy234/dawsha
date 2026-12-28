//! What an Orchestrator run is made of. Saved as it stands, so a field may be added but never renamed.

use crate::factory::{Finding, Role, Shot, Steps, Trying, Weed};
use serde::{Deserialize, Serialize};

/// The most tasks that work at the same time.
pub const MAX_AT_ONCE: usize = 3;

/// Which agent does something, and with which model when one was chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    /// The agent's saved name: `claude`, `codex`, `agy`, or `local` for a model on this PC.
    #[serde(default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// When the work starts. At night it runs from 23:00 to 07:00.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum When {
    #[default]
    Now,
    Tonight,
}

/// Where the whole run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunState {
    /// The Orchestrator reads the project and writes the plan.
    Planning,
    /// The plan waits for the person. Nothing has started.
    NeedsApproval,
    /// Approved, and waits for the night.
    Scheduled,
    Working,
    /// Paused by the person: running steps end, nothing new starts.
    Paused,
    Done,
    /// Ended by the person. Final.
    #[default]
    Stopped,
}

/// Which of the chosen agents a task goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Size {
    Small,
    /// Done by the agent that plans.
    #[default]
    Normal,
    Hard,
}

/// Where one task stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "at")]
pub enum TaskState {
    /// Waits for the tasks it needs, or for a free place.
    Waiting,
    /// Cannot start or go on before the person answers this question.
    NeedsAnswer {
        question: String,
    },
    Working,
    /// Its work is in; the checks run.
    Checking,
    /// Its agent reached a usage limit. `until` is in milliseconds since 1970, when it is known.
    Limited {
        until: Option<i64>,
    },
    /// The checks failed after the retry. The Orchestrator or the person decides.
    Failed,
    /// Stopped by the person; its worktree stays.
    #[default]
    Stopped,
    Done,
}

/// One step a worker reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub text: String,
    #[serde(default)]
    pub done: bool,
    /// How long it took, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub took: Option<i64>,
}

/// The result of one check after a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub name: String,
    pub passed: bool,
    /// The end of its output, cut to a bounded length.
    #[serde(default)]
    pub output: String,
}

/// One task of the plan and what became of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// One sentence: what is true when it is done.
    #[serde(default)]
    pub goal: String,
    /// Project-relative files and folders it may change.
    #[serde(default)]
    pub may_change: Vec<String>,
    #[serde(default)]
    pub reads: Vec<String>,
    /// Ids of the tasks that must be done first.
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub size: Size,
    #[serde(default)]
    pub agent: Agent,
    #[serde(default)]
    pub state: TaskState,
    #[serde(default)]
    pub steps: Vec<Step>,
    /// The branch and the folder of its own worktree, once it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    /// The app's id of the session that does it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub checks: Vec<Check>,
    /// The worker's one-line result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// The files its worktree changed, as of its last finish.
    #[serde(default)]
    pub changed: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<i64>,
    #[serde(default)]
    pub role: Role,
    #[serde(default)]
    pub trying: Trying,
    /// What its agent tried in the app.
    #[serde(default)]
    pub shots: Vec<Shot>,
}

/// Who answered a worker's question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnsweredBy {
    Orchestrator,
    Person,
}

/// A question a worker asked, or one the Orchestrator passed on to the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    /// The task that asks; none when the Orchestrator itself asks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default)]
    pub text: String,
    /// One sentence: why it matters.
    #[serde(default)]
    pub why: String,
    /// At most three short answers to choose from.
    #[serde(default)]
    pub options: Vec<String>,
    /// Whether it waits for the person instead of the Orchestrator.
    #[serde(default)]
    pub for_person: bool,
    #[serde(default)]
    pub asked: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// `Some(true)` is shown as Yes, `Some(false)` as No.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_by: Option<AnsweredBy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered: Option<i64>,
}

/// Something the Orchestrator decided alone; the morning report lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    #[serde(default)]
    pub task: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub at: i64,
}

/// One stretch of work, for the night's hours in the morning report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub from: i64,
    #[serde(default)]
    pub to: i64,
    /// The agent waited for its usage limit in this stretch instead of working.
    #[serde(default)]
    pub waited: bool,
}

/// One goal in one project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    /// The project's folder.
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub when: When,
    /// Ask the person when no rule covers a question. Off: the Orchestrator decides and lists it.
    #[serde(default = "yes")]
    pub ask: bool,
    #[serde(default)]
    pub planner: Agent,
    #[serde(default)]
    pub small: Agent,
    #[serde(default)]
    pub hard: Agent,
    /// The names of the project's checks that run after every task.
    #[serde(default)]
    pub checks: Vec<String>,
    #[serde(default)]
    pub state: RunState,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub questions: Vec<Question>,
    #[serde(default)]
    pub decisions: Vec<Decision>,
    #[serde(default)]
    pub worked: Vec<Report>,
    /// The app's id of the Orchestrator's own session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The branch the finished tasks are collected in. Nothing goes to the project's own branch.
    #[serde(default)]
    pub branch: String,
    /// The commit the run started from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default)]
    pub created: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<i64>,
    /// The steps the person chose beyond building and checking.
    #[serde(default)]
    pub steps: Steps,
    /// How many times it was given to agents that try to break it.
    #[serde(default)]
    pub round: u32,
    #[serde(default)]
    pub findings: Vec<Finding>,
    #[serde(default)]
    pub weeds: Vec<Weed>,
    /// The tasks that went to another agent at a usage limit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves: Vec<crate::moves::Moved>,
}

fn yes() -> bool {
    true
}

impl Run {
    /// How many tasks of the plan are done, of how many. The steps after building do not count.
    pub fn progress(&self) -> (usize, usize) {
        let plan = || self.tasks.iter().filter(|task| task.role == Role::Build);
        let done = plan().filter(|task| task.state == TaskState::Done);
        (done.count(), plan().count())
    }

    /// The oldest question that waits for the person.
    pub fn asks_person(&self) -> Option<&Question> {
        self.questions
            .iter()
            .find(|question| question.for_person && question.answer.is_none())
    }

    /// Whether anything can still happen in this run.
    pub fn is_open(&self) -> bool {
        !matches!(self.state, RunState::Done | RunState::Stopped)
    }

    pub fn task(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|task| task.id == id)
    }
}
