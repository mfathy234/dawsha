//! A task that moves to another agent because its own reached a usage limit. The move is kept with the run, so what was
//! handed over, and how much the new agent may do, survive a restart.

use crate::flow::cut;
use crate::model::{Agent, Run, Task, TaskState};
use crate::prompts::{failures, quoted};
use serde::{Deserialize, Serialize};

/// The most moves a run remembers.
const MOVES_MAX: usize = 50;
const FILES_NAMED: usize = 40;
const HANDOVER_MAX: usize = 5_000;
const LINE_MAX: usize = 300;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Moved {
    pub task: String,
    pub from: Agent,
    pub to: Agent,
    /// The short names the screens use.
    pub from_name: String,
    pub to_name: String,
    pub at: i64,
    /// When the limit that caused it resets, as far as it is known.
    pub until: i64,
    pub files: u32,
    /// Whether the new agent may start with full access: only when the old session had it.
    pub full: bool,
    /// What the new agent is told, and what "See the handover" shows.
    pub handover: String,
}

/// Gives a task that waits at its limit to another agent. None unless it still waits for that very limit, so one limit
/// moves it once.
pub fn moved(run: &Run, to: Moved) -> Option<Run> {
    let task = run.task(&to.task)?;
    let TaskState::Limited { until } = task.state else {
        return None;
    };
    if until != Some(to.until) || task.agent == to.to || !run.is_open() {
        return None;
    }
    let next = crate::flow::map_task(run, &to.task, |task| Task {
        agent: to.to.clone(),
        state: TaskState::Waiting,
        session: None,
        ..task.clone()
    });
    let moves: Vec<Moved> = run.moves.iter().cloned().chain([to]).collect();
    Some(Run {
        moves: kept(&moves),
        ..next
    })
}

/// The newest moves, and each task's last one however old: it says what that task's agent may do.
fn kept(moves: &[Moved]) -> Vec<Moved> {
    let recent = moves.len().saturating_sub(MOVES_MAX);
    moves
        .iter()
        .enumerate()
        .filter(|(at, held)| {
            *at >= recent || !moves[at + 1..].iter().any(|later| later.task == held.task)
        })
        .map(|(_, held)| held.clone())
        .collect()
}

/// The last move of a task.
pub fn last<'a>(run: &'a Run, task: &str) -> Option<&'a Moved> {
    run.moves.iter().rev().find(|held| held.task == task)
}

/// Whether the task's agent may have full access at all: a move never gives what the old session did not have.
pub fn may_have_full(run: &Run, task: &str) -> bool {
    last(run, task).is_none_or(|held| held.full)
}

/// The kinds of agent a task left whose limits have not reset, so it does not go back to them.
pub fn still_out(run: &Run, now: i64) -> impl Iterator<Item = &str> {
    run.moves
        .iter()
        .filter(move |held| held.until > now)
        .map(|held| held.from.kind.as_str())
}

/// What was asked, what is done, what is left and which files changed.
pub fn handover(run: &Run, task: &str, from: &str, files: &[String]) -> String {
    let Some(held) = run.task(task) else {
        return String::new();
    };
    let steps = |done: bool| {
        list(
            held.steps
                .iter()
                .filter(|step| step.done == done)
                .map(|step| step.text.as_str()),
        )
    };
    let mut report = format!(
        "What was asked: {title}. {goal}\nDone:\n{done}\nLeft:\n{left}\nFiles changed:\n{files}",
        title = held.title,
        goal = held.goal,
        done = steps(true),
        left = steps(false),
        files = list(files.iter().take(FILES_NAMED).map(String::as_str)),
    );
    if files.len() > FILES_NAMED {
        report.push_str(&format!("\n- and {} more", files.len() - FILES_NAMED));
    }
    if let Some(note) = &held.summary {
        report.push_str(&format!("\nLast note: {}", cut(note, LINE_MAX)));
    }
    let failed = failures(&held.checks);
    if !failed.is_empty() {
        report.push_str(&format!("\n{failed}"));
    }
    format!(
        "{from} worked on this task before you and reached its usage limit. Its changes are in this worktree. Read them, \
         go on from where it stopped and do not redo finished work.\n{}",
        quoted(&report, HANDOVER_MAX)
    )
}

fn list<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let lines: Vec<String> = lines
        .map(|line| format!("- {}", cut(line, LINE_MAX)))
        .collect();
    if lines.is_empty() {
        "- nothing noted".to_owned()
    } else {
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limited() -> Run {
        let task = Task {
            id: "a".into(),
            title: "Card".into(),
            goal: String::new(),
            may_change: Vec::new(),
            reads: Vec::new(),
            needs: Vec::new(),
            size: Default::default(),
            agent: Agent {
                kind: "codex".into(),
                model: None,
            },
            state: TaskState::Limited { until: Some(100) },
            steps: Vec::new(),
            branch: None,
            worktree: None,
            session: None,
            attempts: 1,
            checks: Vec::new(),
            summary: None,
            changed: Vec::new(),
            started: None,
            ended: None,
            role: Default::default(),
            trying: Default::default(),
            shots: Vec::new(),
        };
        Run {
            tasks: vec![task],
            state: crate::RunState::Working,
            ..serde_json::from_str(r#"{"id":"r"}"#).expect("a run")
        }
    }

    #[test]
    fn one_limit_moves_a_task_once_and_never_widens_its_access() {
        let to = Moved {
            task: "a".into(),
            to: Agent {
                kind: "claude".into(),
                model: Some("sonnet".into()),
            },
            from: Agent {
                kind: "codex".into(),
                model: None,
            },
            until: 100,
            full: false,
            ..Moved::default()
        };
        let next = moved(&limited(), to.clone()).expect("moves");
        assert_eq!(next.task("a").expect("task").state, TaskState::Waiting);
        assert!(!may_have_full(&next, "a"));
        assert_eq!(still_out(&next, 50).collect::<Vec<_>>(), ["codex"]);
        assert!(moved(&next, to).is_none());
    }

    #[test]
    fn trimming_the_moves_keeps_the_last_one_of_every_task() {
        let of = |task: &str| Moved {
            task: task.into(),
            ..Moved::default()
        };
        let moves: Vec<Moved> = std::iter::once(of("old"))
            .chain((0..=MOVES_MAX).map(|_| of("busy")))
            .collect();
        let held = kept(&moves);
        assert_eq!(held.len(), MOVES_MAX + 1);
        assert_eq!(held[0].task, "old");
    }
}
