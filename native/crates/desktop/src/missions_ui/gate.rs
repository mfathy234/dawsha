//! The confirmation gate in front of every mission command: what is asked, named on the message and the button, and the command that runs only after the person confirms.

use dawsha_missions::engine::Command;
use dawsha_missions::merge::TaskRefs;
use dawsha_missions::view::MissionView;

use super::tasks::merge_text;
use crate::missions_ui::board::{task_heading, worker_name};

/// The actions the Missions window asks about. `Handoff` carries the index of the worker in the plan; the task is the index
/// passed with the action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionAction {
    Start,
    Pause,
    Resume,
    Stop,
    Abort,
    Retry,
    Recover,
    Handoff(usize),
}

/// What runs when the person confirms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// A command for the engine.
    Command(Command),
    /// Merge a task's branch into the project checkout.
    Merge(TaskRefs),
    /// Replace the mission's plan with the New mission form's draft.
    Replan,
    /// Take the task with this id out of the New mission form's plan.
    RemoveTask(String),
    /// Close the New mission form and drop what it holds.
    Discard,
}

/// A command waiting for the person to confirm it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub mission_id: String,
    pub revision: i64,
    pub effect: Effect,
    pub title: String,
    pub body: String,
    pub label: String,
    pub danger: bool,
    /// Verification commands that a start will run on this computer, as (task id, command).
    pub commands: Vec<(String, String)>,
}

/// The short name of the task at `index`: its title's first line, or its id when the title is empty.
pub fn task_name(m: &MissionView, index: usize) -> String {
    let Some(task) = m.plan.tasks.get(index) else {
        return m.plan.title.clone();
    };
    let heading = task_heading(&task.title);
    if heading.is_empty() {
        task.id.clone()
    } else {
        heading.to_string()
    }
}

fn plain(m: &MissionView, title: String, body: String, label: String, effect: Effect) -> Ask {
    Ask {
        mission_id: m.id.clone(),
        revision: m.revision,
        effect,
        title,
        body,
        label,
        danger: false,
        commands: Vec::new(),
    }
}

/// Builds the question for an action on a mission (and, for a task action, on the task at `index`).
/// Returns None when the action does not apply, such as a Stop with no running worker on that task.
pub fn ask_for(m: &MissionView, action: MissionAction, index: usize) -> Option<Ask> {
    let mission = m.plan.title.clone();
    match action {
        MissionAction::Pause => Some(plain(
            m,
            mission.clone(),
            "Pause new assignments? Active workers will finish their current assignment.".into(),
            format!("Pause {mission}"),
            Effect::Command(Command::Pause),
        )),
        MissionAction::Resume => Some(plain(
            m,
            mission.clone(),
            "Allow the next eligible work or review to start using your saved settings?".into(),
            format!("Resume {mission}"),
            Effect::Command(Command::Resume),
        )),
        MissionAction::Start => Some(start_ask(m, &mission)),
        MissionAction::Stop => stop_ask(m, index),
        MissionAction::Abort => abort_ask(m),
        MissionAction::Retry => retry_ask(m, index),
        MissionAction::Recover => recover_ask(m, index),
        MissionAction::Handoff(worker) => handoff_ask(m, index, worker),
    }
}

fn start_ask(m: &MissionView, mission: &str) -> Ask {
    let commands: Vec<(String, String)> = m
        .plan
        .tasks
        .iter()
        .filter_map(|t| t.verify_command.as_ref().map(|c| (t.id.clone(), c.clone())))
        .collect();
    let workers: Vec<String> = m.plan.workers.iter().map(worker_name).collect();
    let mut body = format!(
        "Start the approved workers? They can send task details, constraints and the contents of owned files to {}. Changes stay on local task branches. Acceptance criteria are reviewed, not executed as commands.",
        workers.join(", ")
    );
    if !commands.is_empty() {
        body.push_str(
            " These commands will run on this computer, in a clean checkout of each result:",
        );
    }
    let label = match commands.len() {
        0 => format!("Start {mission}"),
        1 => format!("Start {mission} and run 1 command"),
        n => format!("Start {mission} and run {n} commands"),
    };
    Ask {
        mission_id: m.id.clone(),
        revision: m.revision,
        effect: Effect::Command(Command::Approve),
        title: mission.to_string(),
        body,
        label,
        danger: false,
        commands,
    }
}

fn stop_ask(m: &MissionView, index: usize) -> Option<Ask> {
    let task = m.plan.tasks.get(index)?;
    if !m.tasks.get(index)?.active {
        return None;
    }
    let name = task_name(m, index);
    Some(Ask {
        mission_id: m.id.clone(),
        revision: m.revision,
        effect: Effect::Command(Command::Cancel {
            task: Some(task.id.clone()),
        }),
        title: format!("{name} · {}", m.plan.title),
        body: "Stop the active worker and pause the mission? Unsaved output may be lost.".into(),
        label: format!("Stop worker on {name}"),
        danger: true,
        commands: Vec::new(),
    })
}

/// The title of this question is the mission's name: the confirmation words its own heading and button around it.
fn abort_ask(m: &MissionView) -> Option<Ask> {
    let body = match m.status.as_str() {
        "draft" => "is ended for good. It has not started, so nothing else changes.",
        "running" | "paused" => "is ended for good. Running workers are stopped and nothing more starts. Worktrees, branches and finished work stay.",
        _ => return None,
    };
    let mission = m.plan.title.lines().next().unwrap_or_default().to_string();
    Some(Ask {
        mission_id: m.id.clone(),
        revision: m.revision,
        effect: Effect::Command(Command::Abort),
        body: body.into(),
        label: crate::ui::confirm_label(crate::ui::Verb::Abort, &mission),
        title: mission,
        danger: true,
        commands: Vec::new(),
    })
}

fn retry_ask(m: &MissionView, index: usize) -> Option<Ask> {
    let task = m.plan.tasks.get(index)?;
    if m.tasks.get(index)?.state != "failed" {
        return None;
    }
    let name = task_name(m, index);
    Some(plain(
        m,
        format!("{name} · {}", m.plan.title),
        "Queue another attempt using the approved file list and workers?".into(),
        format!("Retry {name}"),
        Effect::Command(Command::Retry {
            task: task.id.clone(),
        }),
    ))
}

fn recover_ask(m: &MissionView, index: usize) -> Option<Ask> {
    let task = m.plan.tasks.get(index)?;
    if !m.tasks.get(index)?.orphaned {
        return None;
    }
    let name = task_name(m, index);
    Some(plain(
        m,
        format!("{name} · {}", m.plan.title),
        "Only recover if you have confirmed the previous worker has stopped. Unfinished changes may need review.".into(),
        format!("Recover {name}"),
        Effect::Command(Command::Recover {
            task: task.id.clone(),
        }),
    ))
}

fn handoff_ask(m: &MissionView, index: usize, worker: usize) -> Option<Ask> {
    let task = m.plan.tasks.get(index)?;
    let member = m.plan.workers.get(worker)?;
    let state = m.tasks.get(index)?;
    if state.state == "done" || state.active || matches!(m.status.as_str(), "draft" | "aborted") {
        return None;
    }
    let name = task_name(m, index);
    let who = worker_name(member);
    Some(plain(
        m,
        format!("{name} · {}", m.plan.title),
        format!("Send the task and its available checkpoint to {who} on its next run?"),
        format!("Hand off {name}"),
        Effect::Command(Command::Handoff {
            task: task.id.clone(),
            worker: member.id.clone(),
        }),
    ))
}

/// The question before a task's branch is merged into the project checkout. `target` and `branch` come from the diff read first.
pub fn merge_ask(m: &MissionView, index: usize, refs: TaskRefs, target: &str) -> Ask {
    let name = task_name(m, index);
    let text = merge_text(&name, &refs.branch, target);
    Ask {
        mission_id: m.id.clone(),
        revision: m.revision,
        title: text.title,
        body: text.body,
        label: text.label,
        danger: false,
        commands: Vec::new(),
        effect: Effect::Merge(refs),
    }
}

/// The question before an edited plan is saved over finished work: the tasks it sends back to the queue are named.
pub fn replan_ask(m: &MissionView, lost: &[String]) -> Ask {
    let mission = &m.plan.title;
    let names = lost.join(", ");
    let (title, what, whose) = match lost {
        [one] => (format!("Reset {one}?"), one.clone(), "its"),
        _ => (
            format!("Reset {} finished tasks?", lost.len()),
            format!("{} tasks", lost.len()),
            "their",
        ),
    };
    let body = format!(
        "Saving these changes to {mission} sends {names} back to the queue and clears {whose} checkpoint and review. Branches already created under mission/ stay in your repository."
    );
    Ask {
        danger: true,
        ..plain(
            m,
            title,
            body,
            format!("Reset {what} in {mission}"),
            Effect::Replan,
        )
    }
}

/// A question about the New mission form itself, which belongs to no saved mission yet.
fn form_ask(title: String, body: String, label: String, effect: Effect) -> Ask {
    Ask {
        mission_id: String::new(),
        revision: 0,
        effect,
        title,
        body,
        label,
        danger: true,
        commands: Vec::new(),
    }
}

/// The question before a task leaves the plan being built.
pub fn remove_task_ask(mission: &str, id: &str, name: &str) -> Ask {
    form_ask(
        format!("Remove {name}?"),
        format!("{name} and its files, criteria and estimates leave the plan of {mission}. Nothing in your repository changes."),
        format!("Remove {name}"),
        Effect::RemoveTask(id.to_string()),
    )
}

/// The question before the New mission form is closed with work in it. `saved` says whether it edits a saved mission.
pub fn discard_ask(mission: &str, saved: bool) -> Ask {
    let (title, body, label) = if saved {
        (
            format!("Discard your changes to {mission}?"),
            format!(
                "The edits you made to {mission} are dropped. The saved mission stays as it is."
            ),
            format!("Discard changes to {mission}"),
        )
    } else {
        (
            format!("Discard {mission}?"),
            format!("The goal and the plan you made for {mission} are dropped. Nothing was saved."),
            format!("Discard {mission}"),
        )
    };
    form_ask(title, body, label, Effect::Discard)
}

/// Opens the question; a new one replaces an older one still waiting.
pub fn open(slot: &mut Option<Ask>, ask: Ask) {
    *slot = Some(ask);
}

/// Dismisses the question without running anything.
pub fn cancel(slot: &mut Option<Ask>) {
    *slot = None;
}

/// Takes the waiting question when there is one. Only a confirmed question runs its effect.
pub fn take_confirmed(slot: &mut Option<Ask>) -> Option<Ask> {
    slot.take()
}
