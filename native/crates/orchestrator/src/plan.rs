//! The plan the Orchestrator writes: what a task list must be, and what writing it does to a run. Writing a plan never
//! starts anything.

use crate::factory::Role;
use crate::model::{Agent, Run, RunState, Size, Task, TaskState};
use crate::paths;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// The most tasks a plan holds.
pub const TASKS_MAX: usize = 40;
/// The most paths one task may name, to change or to read.
pub const PATHS_MAX: usize = 60;
const ID_MAX: usize = 40;
const TITLE_MAX: usize = 80;
const GOAL_MAX: usize = 600;

/// One task as the Orchestrator writes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Draft {
    pub id: String,
    pub title: String,
    pub goal: String,
    pub may_change: Vec<String>,
    #[serde(default)]
    pub reads: Vec<String>,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub size: Size,
}

impl Agent {
    /// The agent a task of this size goes to.
    pub fn for_size(run: &Run, size: Size) -> Agent {
        match size {
            Size::Small => run.small.clone(),
            Size::Normal => run.planner.clone(),
            Size::Hard => run.hard.clone(),
        }
    }
}

/// Whether a task's definition and state are fixed: anything but one that still waits and has no worktree. Only the
/// person's Retry makes a stopped or failed task wait again.
pub fn started(task: &Task) -> bool {
    task.branch.is_some() || task.state != TaskState::Waiting
}

/// Names the plan as it is shown, so agreeing to it cannot agree to one written after.
pub fn revision(run: &Run) -> u64 {
    // Only the tasks the plan names: what Dawsha adds after building changes nothing the person agreed to.
    let parts = run.tasks.iter().filter(|t| t.role == Role::Build).map(|t| {
        serde_json::json!([
            t.id,
            t.title,
            t.goal,
            t.may_change,
            t.reads,
            t.needs,
            t.size
        ])
        .to_string()
    });
    // FNV-1a.
    parts
        .flat_map(|part| part.into_bytes().into_iter().chain([0]))
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

fn one_line(text: &str, max: usize) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let fits = !text.is_empty() && text.chars().count() <= max;
    (fits && !text.chars().any(char::is_control)).then_some(text)
}

fn list(id: &str, given: &[String], what: &str) -> Result<Vec<String>, String> {
    if given.len() > PATHS_MAX {
        return Err(format!(
            "Task {id} names more than {PATHS_MAX} paths to {what}."
        ));
    }
    let mut seen = HashSet::new();
    let mut kept = Vec::new();
    for path in given {
        let clean = paths::clean(path).ok_or_else(|| {
            format!("Task {id}: \"{path}\" is not a path a task may {what}. Use paths inside the project.")
        })?;
        if seen.insert(clean.to_lowercase()) {
            kept.push(clean);
        }
    }
    Ok(kept)
}

fn checked(draft: &Draft) -> Result<Draft, String> {
    let id = draft.id.trim();
    let good = !id.is_empty()
        && id.len() <= ID_MAX
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !good {
        return Err("Give every task a short id of letters, digits and dashes.".into());
    }
    let title = one_line(&draft.title, TITLE_MAX)
        .ok_or_else(|| format!("Task {id} needs a title of at most {TITLE_MAX} characters."))?;
    let goal = one_line(&draft.goal, GOAL_MAX)
        .ok_or_else(|| format!("Task {id} needs a goal of at most {GOAL_MAX} characters."))?;
    let may_change = list(id, &draft.may_change, "change")?;
    if may_change.is_empty() {
        return Err(format!("Task {id} needs at least one path it may change."));
    }
    let mut needs = draft.needs.clone();
    needs.sort();
    needs.dedup();
    Ok(Draft {
        id: id.to_string(),
        title,
        goal,
        may_change,
        reads: list(id, &draft.reads, "read")?,
        needs,
        size: draft.size,
    })
}

/// Unique ids, needs that exist, and an order without circles.
fn check_order(tasks: &[Task]) -> Result<(), String> {
    let mut ids = HashSet::new();
    if let Some(twice) = tasks.iter().find(|t| !ids.insert(t.id.as_str())) {
        return Err(format!("Two tasks have the id {}.", twice.id));
    }
    for task in tasks {
        if let Some(missing) = task.needs.iter().find(|id| !ids.contains(id.as_str())) {
            return Err(format!(
                "Task {} needs {missing}, which is not in the plan.",
                task.id
            ));
        }
    }
    let mut open = ids;
    while !open.is_empty() {
        let ready = tasks.iter().find(|t| {
            open.contains(t.id.as_str()) && t.needs.iter().all(|id| !open.contains(id.as_str()))
        });
        match ready {
            Some(task) => open.remove(task.id.as_str()),
            None => return Err("The tasks need each other in a circle.".into()),
        };
    }
    Ok(())
}

fn fresh(run: &Run, draft: Draft, held: Option<&Task>) -> Task {
    // The agent the person picked for this task stays while its size does.
    let agent = held.filter(|held| held.size == draft.size).map_or_else(
        || Agent::for_size(run, draft.size),
        |held| held.agent.clone(),
    );
    Task {
        id: draft.id,
        title: draft.title,
        goal: draft.goal,
        may_change: draft.may_change,
        reads: draft.reads,
        needs: draft.needs,
        size: draft.size,
        agent,
        state: TaskState::Waiting,
        steps: Vec::new(),
        branch: None,
        worktree: None,
        session: None,
        attempts: 0,
        checks: Vec::new(),
        summary: None,
        changed: Vec::new(),
        started: None,
        ended: None,
        role: Default::default(),
        trying: Default::default(),
        shots: Vec::new(),
    }
}

fn same(held: &Task, draft: &Draft) -> bool {
    held.title == draft.title
        && held.goal == draft.goal
        && held.may_change == draft.may_change
        && held.needs == draft.needs
        && held.size == draft.size
}

/// Whether a task asks for more than what the person agreed to.
fn widened(old: Option<&Task>, new: &Task) -> bool {
    old.is_none_or(|old| {
        old.goal != new.goal
            || old.size != new.size
            || !paths::outside(&old.may_change, &new.may_change).is_empty()
    })
}

/// The run with this plan. New or widened tasks in an approved run put it back to waiting for the person.
pub fn set(run: &Run, drafts: &[Draft]) -> Result<Run, String> {
    if run.state == RunState::Stopped {
        return Err("The person stopped this run.".into());
    }
    if drafts.is_empty() || drafts.len() > TASKS_MAX {
        return Err(format!("Give 1 to {TASKS_MAX} tasks."));
    }
    let mut tasks = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let draft = checked(draft)?;
        let held = run.task(&draft.id);
        if held.is_some_and(|held| held.role != Role::Build) {
            return Err(format!(
                "Task {} is one Dawsha added after building. Choose another id.",
                draft.id
            ));
        }
        match held.filter(|held| started(held)) {
            Some(held) if same(held, &draft) => tasks.push(held.clone()),
            Some(held) => {
                return Err(format!(
                    "Task {} has already started and cannot change. Add a new task instead.",
                    held.id
                ))
            }
            None => tasks.push(fresh(run, draft, held)),
        }
    }
    // Started work is never dropped from the plan, nor what Dawsha added after building.
    let left: Vec<Task> = run
        .tasks
        .iter()
        .filter(|held| started(held) || held.role != Role::Build)
        .filter(|held| !tasks.iter().any(|t| t.id == held.id))
        .cloned()
        .collect();
    let tasks: Vec<Task> = left.into_iter().chain(tasks).collect();
    let own = |task: &&Task| task.role == Role::Build;
    if tasks.iter().filter(own).count() > TASKS_MAX {
        return Err(format!("A plan holds at most {TASKS_MAX} tasks."));
    }
    check_order(&tasks)?;
    let added = |id: &String| tasks.iter().any(|t| t.id == *id && t.role != Role::Build);
    if let Some(task) = tasks.iter().filter(own).find(|t| t.needs.iter().any(added)) {
        return Err(format!(
            "Task {} needs a task Dawsha added after building. Name tasks of your plan.",
            task.id
        ));
    }
    let more = tasks
        .iter()
        .filter(own)
        .any(|task| !started(task) && widened(run.task(&task.id), task));
    let state = match run.state {
        RunState::Planning => RunState::NeedsApproval,
        _ if more => RunState::NeedsApproval,
        state => state,
    };
    let ended = run.ended.filter(|_| state == RunState::Done);
    Ok(Run {
        tasks,
        state,
        ended,
        ..run.clone()
    })
}
