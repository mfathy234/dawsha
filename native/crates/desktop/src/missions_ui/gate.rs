//! The confirmation gate in front of every mission command: what is asked, named on the message and the button, and the command that runs only after the person confirms.

use dawsha_missions::engine::Command;
use dawsha_missions::view::MissionView;

/// The commands the Missions window sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionAction {
    Start,
    Pause,
    Resume,
    Stop,
}

/// A command waiting for the person to confirm it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub mission_id: String,
    pub revision: i64,
    pub command: Command,
    pub title: String,
    pub body: String,
    pub label: String,
    pub danger: bool,
    /// Verification commands that a start will run on this computer, as (task id, command).
    pub commands: Vec<(String, String)>,
}

/// Builds the question for an action on a mission (and, for Stop, on the task at `index`).
/// Returns None when the action does not apply: a Stop with no running worker on that task.
pub fn ask_for(m: &MissionView, action: MissionAction, index: usize) -> Option<Ask> {
    let mission = m.plan.title.clone();
    let base = |title: String, body: String, label: String, command: Command| Ask {
        mission_id: m.id.clone(),
        revision: m.revision,
        command,
        title,
        body,
        label,
        danger: false,
        commands: Vec::new(),
    };
    match action {
        MissionAction::Pause => Some(base(
            mission.clone(),
            "Pause new assignments? Active workers will finish their current assignment.".into(),
            format!("Pause {mission}"),
            Command::Pause,
        )),
        MissionAction::Resume => Some(base(
            mission.clone(),
            "Allow the next eligible work or review to start using your saved settings?".into(),
            format!("Resume {mission}"),
            Command::Resume,
        )),
        MissionAction::Start => Some(start_ask(m, &mission)),
        MissionAction::Stop => stop_ask(m, index),
    }
}

fn start_ask(m: &MissionView, mission: &str) -> Ask {
    let commands: Vec<(String, String)> = m
        .plan
        .tasks
        .iter()
        .filter_map(|t| t.verify_command.as_ref().map(|c| (t.id.clone(), c.clone())))
        .collect();
    let workers: Vec<String> = m
        .plan
        .workers
        .iter()
        .map(crate::missions_ui::board::worker_name)
        .collect();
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
        command: Command::Approve,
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
    let name = crate::missions_ui::board::task_heading(&task.title);
    let name = if name.is_empty() {
        task.id.as_str()
    } else {
        name
    };
    Some(Ask {
        mission_id: m.id.clone(),
        revision: m.revision,
        command: Command::Cancel {
            task: Some(task.id.clone()),
        },
        title: format!("{name} · {}", m.plan.title),
        body: "Stop the active worker and pause the mission? Unsaved output may be lost.".into(),
        label: format!("Stop worker on {name}"),
        danger: true,
        commands: Vec::new(),
    })
}

/// Opens the question; a new one replaces an older one still waiting.
pub fn open(slot: &mut Option<Ask>, ask: Ask) {
    *slot = Some(ask);
}

/// Dismisses the question without running anything.
pub fn cancel(slot: &mut Option<Ask>) {
    *slot = None;
}

/// Takes the waiting command when there is one. Only a confirmed question runs its command.
pub fn take_confirmed(slot: &mut Option<Ask>) -> Option<Ask> {
    slot.take()
}
