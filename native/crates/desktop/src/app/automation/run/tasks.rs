//! Following the queue's running tasks to their end and starting the next ones.

use super::{begin, pane_of, Owner, EXITED, GONE};
use crate::app::automation::{commit, keep};
use crate::app::{App, Msg};
use crate::automation::queue::{self, Activity, Outcome};
use crate::automation::saved::TaskState;
use dawsha_status::rules::RuleState;
use iced::Task;

fn activity_of(app: &App, pane: Option<&str>) -> Activity {
    let Some(at) = pane.and_then(|key| pane_of(app, key)) else {
        return Activity::Gone;
    };
    let pane = &app.panes[at];
    if let Some(code) = pane.exit {
        return Activity::Exited(code);
    }
    match pane.activity {
        Some(RuleState::Working | RuleState::Blocked) => Activity::Busy,
        _ => Activity::Idle,
    }
}

/// Follows the running tasks to done or failed.
pub(super) fn reconcile(app: &mut App) {
    let running: Vec<(String, Option<String>)> = app
        .settings
        .automation
        .tasks()
        .filter(|t| t.state == TaskState::Running && !app.automation.launching(&t.id))
        .map(|t| (t.id.clone(), t.pane.clone()))
        .collect();
    for (id, pane) in running {
        let activity = activity_of(app, pane.as_deref());
        let tracker = app
            .automation
            .trackers
            .get(&id)
            .copied()
            .unwrap_or_default();
        let (tracker, outcome) = queue::next_state(tracker, activity);
        app.automation.trackers.insert(id.clone(), tracker);
        if outcome == Outcome::Running {
            continue;
        }
        app.automation.trackers.remove(&id);
        keep(app, |a| {
            let Some(task) = a.task_mut(&id) else { return };
            if outcome == Outcome::Done {
                task.state = TaskState::Done;
            } else {
                task.state = TaskState::Failed;
                let why = if activity == Activity::Gone {
                    GONE
                } else {
                    EXITED
                };
                task.error = Some(why.to_string());
            }
        });
    }
}

/// Starts the queued tasks that have a free slot, each recorded as running before its session starts.
pub(super) fn start_next(app: &mut App) -> Task<Msg> {
    let mut starts = Vec::new();
    for project in app.automation.active.clone() {
        let held = &app.settings.automation;
        let own: Vec<_> = held.tasks().filter(|t| t.project == project).collect();
        let waiting = own
            .iter()
            .any(|t| matches!(t.state, TaskState::Queued | TaskState::Running));
        if !waiting {
            app.automation.active.remove(&project);
            app.status = "The queue has finished.".into();
            continue;
        }
        let next: Vec<String> = queue::available(&own, held.concurrency)
            .iter()
            .map(|t| t.id.clone())
            .collect();
        for id in next {
            let claimed = commit(app, |a| {
                if let Some(task) = a.task_mut(&id) {
                    task.state = TaskState::Running;
                    task.pane = None;
                    task.error = None;
                }
            });
            if let Err(error) = claimed {
                app.status = format!("Could not save settings, so the queue was stopped: {error}");
                app.automation.active.remove(&project);
                break;
            }
            let held = &app.settings.automation;
            let Some(task) = held.task(&id) else { continue };
            let agent = task.agent.unwrap_or(held.agent);
            let prompt = task.prompt.clone();
            app.automation.trackers.remove(&id);
            starts.push(begin(app, Owner::Task(id), &project, agent, &prompt, true));
        }
    }
    Task::batch(starts)
}
