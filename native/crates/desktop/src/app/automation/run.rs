//! Starting what is due. A start is recorded and saved first; the folder is checked and the worktree made
//! off the window's thread; the agent starts, and the prompt is pasted once its input box is up.

mod advance;
mod state;
mod tasks;

pub use state::State;
use state::{Launch, Owner, Stage};

use super::{commit, keep, AutomationMsg};
use crate::app::files::scm::baseline_key;
use crate::app::{App, Msg};
use crate::automation::saved::{Agent, RunRecord, TaskState};
use crate::automation::{clean_prompt, schedules};
use crate::worktree_launch::{create_worktree, short_id};
use chrono::Local;
use dawsha_core::{ids::SessionId, local_path::is_local};
use iced::Task;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

const SCHEDULE_EVERY_MS: i64 = 60_000;
const QUEUE_EVERY: Duration = Duration::from_secs(2);
/// Time for the sessions that outlived the window to appear before a running task counts as closed.
const SETTLE: Duration = Duration::from_secs(15);
const SPAWN_WAIT: Duration = Duration::from_secs(30);
const READY_WAIT: Duration = Duration::from_secs(60);
/// Request ids far from the ones the "Ask agent" question hands out.
const REQUEST_BASE: u64 = 1 << 62;

const GONE: &str = "The session was closed before it finished.";
const EXITED: &str = "The agent exited with an error.";
const NO_PROJECT: &str = "The project no longer exists.";
const NOT_LOCAL: &str = "Network and device paths are not opened.";
const NOT_STARTED: &str = "The session could not be started.";
const NOT_READY: &str = "The agent was not ready, so the prompt was not sent.";
const TYPED: &str = "You typed in the session, so the prompt was not sent.";
const NOT_SUBMITTED: &str = "The prompt is in the session but was not sent. Press Enter there.";

/// The open pane a saved run or task names.
pub fn pane_of(app: &App, key: &str) -> Option<usize> {
    app.panes.iter().position(|pane| {
        pane.launch
            .as_ref()
            .is_some_and(|l| baseline_key(pane.snapshot.session, l.started_at) == key)
    })
}

/// Whether the file on disk already says this occurrence ran, as another copy of the app would have written.
fn ran_elsewhere(app: &App, id: &str, at: i64) -> bool {
    let Some(text) = app
        .settings_file
        .as_deref()
        .and_then(|path| std::fs::read_to_string(path).ok())
    else {
        return false;
    };
    let (saved, _) = crate::settings::parse(&text);
    saved
        .automation
        .schedule(id)
        .is_some_and(|s| s.last_run_at.is_some_and(|last| last >= at))
}

fn started(at: i64) -> RunRecord {
    RunRecord {
        at,
        failed: false,
        pane: None,
        error: None,
    }
}

/// Starts what is due and stamps the enabled schedules as checked, in one save before anything starts.
fn check_schedules(app: &mut App, now: i64) -> Task<Msg> {
    let held = &app.settings.automation;
    let mut due = Vec::new();
    for (id, at) in schedules::due(held.schedules(), now, &Local) {
        if !app.automation.starting(&id) && !ran_elsewhere(app, &id, at) {
            due.push(id);
        }
    }
    let saved = commit(app, |a| {
        for schedule in a.schedules_mut().filter(|s| s.enabled) {
            schedule.last_checked_at = Some(now);
            if due.contains(&schedule.id) {
                schedule.record(started(now));
            }
        }
    });
    if let Err(error) = saved {
        app.status = if due.is_empty() {
            format!("Could not save settings: {error}")
        } else {
            format!("Could not save settings, so no scheduled run was started: {error}")
        };
        return Task::none();
    }
    let starts: Vec<_> = due
        .into_iter()
        .map(|id| begin_schedule(app, id, now))
        .collect();
    Task::batch(starts)
}

/// Starts a schedule at once, recorded first like a due one.
pub(super) fn run_now(app: &mut App, id: &str, now: i64) -> Task<Msg> {
    if app.automation.starting(id) || app.settings.automation.schedule(id).is_none() {
        return Task::none();
    }
    let record = keep(app, |a| {
        if let Some(s) = a.schedules_mut().find(|s| s.id == id) {
            s.record(started(now));
        }
    });
    if record {
        begin_schedule(app, id.to_string(), now)
    } else {
        Task::none()
    }
}

fn begin_schedule(app: &mut App, id: String, at: i64) -> Task<Msg> {
    let Some(s) = app.settings.automation.schedule(&id) else {
        return Task::none();
    };
    let (project, agent, prompt, worktree) =
        (s.project.clone(), s.agent, s.prompt.clone(), s.worktree);
    begin(
        app,
        Owner::Schedule { id, at },
        &project,
        agent,
        &prompt,
        worktree,
    )
}

/// The folder a start runs in: the project's own, or a new worktree of it.
fn prepare(folder: &str, worktree: bool) -> Result<String, String> {
    match std::fs::metadata(folder) {
        Ok(found) if !found.is_dir() => return Err("This path is not a folder.".into()),
        Ok(_) => {}
        Err(_) => return Err("This folder does not exist.".into()),
    }
    if !worktree {
        return Ok(folder.to_string());
    }
    let made = create_worktree(folder, &short_id(SystemTime::now()), None)?;
    crate::worktree_setup::forget_pending(&made.path);
    Ok(made.path)
}

fn begin(
    app: &mut App,
    owner: Owner,
    project: &str,
    agent: Agent,
    prompt: &str,
    worktree: bool,
) -> Task<Msg> {
    let folder = app
        .settings
        .sidebar
        .projects
        .iter()
        .find(|p| p.id == project)
        .map(|p| p.folder.clone());
    let prompt = clean_prompt(prompt);
    let refused = match &folder {
        None => Some(NO_PROJECT),
        Some(folder) if !is_local(Path::new(folder)) => Some(NOT_LOCAL),
        Some(_) if prompt.is_empty() => Some("Enter the prompt to send."),
        Some(_) => None,
    };
    if let Some(error) = refused {
        fail(app, &owner, error);
        return Task::none();
    }
    let folder = folder.unwrap_or_default();
    app.automation.requests += 1;
    let request = REQUEST_BASE + app.automation.requests;
    app.automation.launches.push(Launch {
        request,
        owner,
        agent,
        prompt,
        stage: Stage::Preparing,
        named: false,
    });
    crate::work::perform(async move { prepare(&folder, worktree) }, move |result| {
        Msg::Automation(AutomationMsg::Prepared(request, result))
    })
}

fn at_request(app: &App, request: u64) -> Option<usize> {
    app.automation
        .launches
        .iter()
        .position(|l| l.request == request)
}

/// Drops a start and records why it did not finish.
fn stop(app: &mut App, request: u64, error: &str) {
    let Some(at) = at_request(app, request) else {
        return;
    };
    let launch = app.automation.launches.remove(at);
    fail(app, &launch.owner, error);
}

fn fail(app: &mut App, owner: &Owner, error: &str) {
    match owner {
        Owner::Schedule { id, at } => {
            let name = app
                .settings
                .automation
                .schedule(id)
                .map(|s| s.name.clone())
                .unwrap_or_default();
            keep(app, |a| {
                let Some(s) = a.schedules_mut().find(|s| &s.id == id) else {
                    return;
                };
                if let Some(run) = s.runs.iter_mut().find(|r| r.at == *at) {
                    run.failed = true;
                    run.error = Some(error.to_string());
                }
            });
            app.status = format!("The scheduled run \"{name}\" did not start. {error}");
        }
        Owner::Task(id) => {
            keep(app, |a| {
                if let Some(task) = a.task_mut(id) {
                    task.state = TaskState::Failed;
                    task.error = Some(error.to_string());
                }
            });
        }
    }
}

pub(super) fn prepared(app: &mut App, request: u64, result: Result<String, String>) {
    let Some(at) = at_request(app, request) else {
        return;
    };
    let cwd = match result {
        Ok(cwd) => cwd,
        Err(error) => return stop(app, request, &error),
    };
    let index = match app.automation.launches[at].agent {
        Agent::Claude => 1,
        Agent::Codex => 2,
    };
    app.automation.launches[at].stage = Stage::Spawning(Instant::now() + SPAWN_WAIT);
    let spawned = crate::app::launch::spawn_request(app, index, Vec::new(), cwd, Some(request));
    if spawned.is_none() {
        stop(app, request, NOT_STARTED);
    }
}

pub(super) fn spawned(app: &mut App, request: u64, session: Option<SessionId>) {
    let Some(at) = at_request(app, request) else {
        return;
    };
    match session {
        Some(session) => {
            app.automation.launches[at].stage =
                Stage::Waiting(session, Instant::now() + READY_WAIT);
        }
        None => stop(app, request, NOT_STARTED),
    }
}

pub(super) fn start_queue(app: &mut App, project: String) -> Task<Msg> {
    app.automation.active.insert(project);
    tasks::start_next(app)
}

/// The window's tick, with the wall clock as `now_ms`. With nothing enabled, queued or under way it
/// does nothing.
pub fn tick(app: &mut App, now_ms: i64, now: Instant) -> Task<Msg> {
    let first = *app.automation.first_tick.get_or_insert(now);
    let requests: Vec<u64> = app.automation.launches.iter().map(|l| l.request).collect();
    for request in requests {
        advance::advance(app, request, now);
    }
    if app.automation.launches.is_empty() {
        app.automation.typed.clear();
    }
    let mut tasks = Vec::new();
    let held = &app.settings.automation;
    let scheduled = held.schedules().any(|s| s.enabled);
    let queued =
        !app.automation.active.is_empty() || held.tasks().any(|t| t.state == TaskState::Running);
    let due = app
        .automation
        .checked
        .is_none_or(|at| now_ms < at || now_ms - at >= SCHEDULE_EVERY_MS);
    if scheduled && due {
        app.automation.checked = Some(now_ms);
        tasks.push(check_schedules(app, now_ms));
    }
    let pump = app
        .automation
        .pumped
        .is_none_or(|at| now.duration_since(at) >= QUEUE_EVERY);
    if queued && pump {
        app.automation.pumped = Some(now);
        if now.duration_since(first) >= SETTLE {
            tasks::reconcile(app);
        }
        tasks.push(tasks::start_next(app));
    }
    Task::batch(tasks)
}
