//! The pure rules of the Missions board: status words, task states, milestone grouping, durations and the next step the window suggests.

use dawsha_missions::view::MissionView;
use dawsha_missions::workers::worker_preset;
use dawsha_missions::Worker;

/// A mission status as the window words it: the label and the key its pill is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusPill {
    pub label: &'static str,
    pub key: &'static str,
}

/// The pill for a mission: a mission with a failed task reads as paused, as the Dawsha 1 window does.
pub fn status_pill(m: &MissionView) -> StatusPill {
    let word = if m.status != "aborted" && m.tasks.iter().any(|t| t.state == "failed") {
        "paused"
    } else {
        m.status.as_str()
    };
    match word {
        "draft" => StatusPill {
            label: "Draft",
            key: "draft",
        },
        "running" => StatusPill {
            label: "Running",
            key: "running",
        },
        "paused" => StatusPill {
            label: "Paused",
            key: "paused",
        },
        "complete" => StatusPill {
            label: "Complete",
            key: "complete",
        },
        "aborted" => StatusPill {
            label: "Aborted",
            key: "aborted",
        },
        _ => StatusPill {
            label: "Unknown",
            key: "unknown",
        },
    }
}

/// What a task row is drawn as: its state, with an active attempt shown as work and an orphaned one as interrupted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKey {
    Queued,
    Work,
    Review,
    Done,
    Failed,
    Interrupted,
}

/// The key of task `i`, or None when the index is outside the plan.
pub fn task_key(m: &MissionView, i: usize) -> Option<TaskKey> {
    let t = m.tasks.get(i)?;
    Some(if t.orphaned {
        TaskKey::Interrupted
    } else {
        match t.state.as_str() {
            "done" => TaskKey::Done,
            "failed" => TaskKey::Failed,
            "review" => TaskKey::Review,
            _ if t.active => TaskKey::Work,
            _ => TaskKey::Queued,
        }
    })
}

/// The tasks this task waits for that are not done yet, in the order the plan lists them.
pub fn open_needs(m: &MissionView, i: usize) -> Vec<String> {
    let Some(task) = m.plan.tasks.get(i) else {
        return Vec::new();
    };
    task.needs
        .iter()
        .filter(|id| !is_done(m, id))
        .cloned()
        .collect()
}

fn is_done(m: &MissionView, id: &str) -> bool {
    m.plan
        .tasks
        .iter()
        .zip(&m.tasks)
        .any(|(task, progress)| task.id == id && progress.state == "done")
}

/// The word a task row shows: what it is doing now, or whether it can start.
pub fn task_word(m: &MissionView, i: usize) -> &'static str {
    match task_key(m, i) {
        Some(TaskKey::Work) => "Working",
        Some(TaskKey::Review) => "In review",
        Some(TaskKey::Done) => "Done",
        Some(TaskKey::Failed) => "Failed",
        Some(TaskKey::Interrupted) => "Interrupted",
        Some(TaskKey::Queued) if m.status == "draft" => "Not started",
        Some(TaskKey::Queued) if m.status == "aborted" => "Not run",
        Some(TaskKey::Queued) if !open_needs(m, i).is_empty() => "Waiting",
        Some(TaskKey::Queued) => "Ready",
        None => "Unknown",
    }
}

/// The prerequisite line under a task: none, all done, or what it still waits for.
pub fn prerequisite_text(m: &MissionView, i: usize) -> String {
    let Some(task) = m.plan.tasks.get(i) else {
        return String::new();
    };
    if task.needs.is_empty() {
        return "No prerequisites".into();
    }
    let needs = task.needs.join(", ");
    let open = open_needs(m, i);
    if open.is_empty() {
        format!("After {needs}, all done")
    } else if open.len() < task.needs.len() {
        format!("After {needs}, waiting for {}", open.join(", "))
    } else {
        format!("After {needs}")
    }
}

/// An estimate in minutes as a short duration: "45 min", "2 h" or "1.5 h".
pub fn duration(minutes: i64) -> String {
    if minutes < 60 {
        return format!("{minutes} min");
    }
    if minutes % 60 == 0 {
        return format!("{} h", minutes / 60);
    }
    format!("{:.1} h", minutes as f64 / 60.0)
}

/// A milestone's tasks in plan order, with the minutes they estimate and how many are in each flow state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MilestoneGroup {
    pub name: String,
    pub indexes: Vec<usize>,
    pub minutes: i64,
    pub done: usize,
    pub review: usize,
    pub work: usize,
    pub failed: usize,
}

/// The milestones of a mission, in the order their first task appears.
pub fn milestones(m: &MissionView) -> Vec<MilestoneGroup> {
    let mut groups: Vec<MilestoneGroup> = Vec::new();
    for (i, task) in m.plan.tasks.iter().enumerate() {
        let position = match groups.iter().position(|g| g.name == task.milestone) {
            Some(position) => position,
            None => {
                groups.push(MilestoneGroup {
                    name: task.milestone.clone(),
                    indexes: Vec::new(),
                    minutes: 0,
                    done: 0,
                    review: 0,
                    work: 0,
                    failed: 0,
                });
                groups.len() - 1
            }
        };
        let group = &mut groups[position];
        group.indexes.push(i);
        group.minutes += task.minutes;
        match task_key(m, i) {
            Some(TaskKey::Done) => group.done += 1,
            Some(TaskKey::Review) => group.review += 1,
            Some(TaskKey::Work) => group.work += 1,
            Some(TaskKey::Failed) => group.failed += 1,
            _ => {}
        }
    }
    groups
}

/// A milestone name without its leading number ("2. Build the form" reads "Build the form").
pub fn milestone_label(name: &str) -> &str {
    let trimmed = name.trim_start();
    let digits = trimmed.len()
        - trimmed
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .len();
    if digits == 0 {
        return name;
    }
    let rest = &trimmed[digits..];
    match rest.chars().next() {
        Some('.' | ')' | ':') => rest[1..].trim_start(),
        _ => name,
    }
}

/// The task indexes that wait for the reviewer, for the Review tab.
pub fn review_indexes(m: &MissionView) -> Vec<usize> {
    m.tasks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.state == "review")
        .map(|(i, _)| i)
        .collect()
}

/// The callout under the header: a failed task needs a decision, a draft waits for approval, or the mission says what it waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextStep {
    pub title: &'static str,
    pub text: String,
    pub bad: bool,
}

/// What the callout says next, or None when nothing needs the person.
pub fn next_step(m: &MissionView) -> Option<NextStep> {
    if m.status == "aborted" {
        return None;
    }
    if let Some(failed) = m
        .plan
        .tasks
        .iter()
        .enumerate()
        .find(|(i, _)| m.tasks.get(*i).is_some_and(|t| t.state == "failed"))
    {
        return Some(NextStep {
            title: "A task needs a decision",
            text: format!(
                "Paused after {} failed. Retry it, or hand it to another worker.",
                failed.1.id
            ),
            bad: true,
        });
    }
    if let Some(waiting) = m.waiting.as_ref() {
        return Some(NextStep {
            title: "Next",
            text: waiting.clone(),
            bad: false,
        });
    }
    (m.status == "draft").then(|| NextStep {
        title: "Ready when you are",
        text: "Waiting for your approval. No worker has started and nothing has left this machine."
            .into(),
        bad: false,
    })
}

/// The worker's name as the window shows it: its preset's name, then its model or provider.
pub fn worker_name(worker: &Worker) -> String {
    let name = worker_preset(&worker.id, None)
        .map(|p| p.name)
        .unwrap_or(worker.id.as_str());
    let detail = worker
        .model
        .as_deref()
        .filter(|m| !m.is_empty())
        .unwrap_or(worker.provider.as_str());
    format!("{name} · {detail}")
}

/// The worker a task is on, named from the plan, or the id when the plan no longer lists it.
pub fn worker_label(m: &MissionView, id: &str) -> String {
    m.plan
        .workers
        .iter()
        .find(|w| w.id == id)
        .map(worker_name)
        .unwrap_or_else(|| id.to_string())
}

/// A task's title as its first line, the heading the window shows.
pub fn task_heading(title: &str) -> &str {
    title.trim().split('\n').next().unwrap_or(title).trim()
}
