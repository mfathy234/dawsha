//! Changing a run, telling its sessions, and starting what may start.

use super::{factory, finish, launch};
use crate::app::{App, Msg};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_orchestrator::factory::{Role, Trying};
use dawsha_orchestrator::{schedule, Run, RunState, TaskState};
use iced::Task;
use std::sync::Arc;

pub(super) fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Whether it is between 23:00 and 07:00 on this PC.
pub(super) fn night(now: i64) -> bool {
    dawsha_orchestrator::night::open(now, &chrono::Local)
}

pub(super) fn run_of(app: &App, id: &str) -> Option<Arc<Run>> {
    app.orchestrator.run(id).cloned()
}

/// Keeps a run as it now is and writes it, when it changed at all.
pub(super) fn put(app: &mut App, run: Run) {
    if app
        .orchestrator
        .run(&run.id)
        .is_some_and(|held| **held == run)
    {
        return;
    }
    let run = Arc::new(run);
    app.orchestrator.put(Arc::clone(&run));
    if let Some(saver) = &app.orchestrator.engine.saver {
        saver.run(run);
    }
}

pub(super) fn change(app: &mut App, id: &str, to: impl FnOnce(&Run) -> Run) {
    if let Some(run) = run_of(app, id) {
        put(app, to(&run));
    }
}

pub(super) fn open_session(app: &App, run: &str, task: Option<&str>) -> Option<SessionId> {
    let session = app.orchestrator.session_of(run, task)?;
    app.panes
        .iter()
        .any(|pane| pane.snapshot.session == session && !pane.ended())
        .then_some(session)
}

/// Puts words in the queue of a session of the run; it gets them once it can take them. False when no such session
/// is open.
pub(super) fn tell(app: &mut App, run: &str, task: Option<&str>, words: &str) -> bool {
    // Words typed into a session that is still starting would break its first prompt.
    if let Some(launch) = app
        .orchestrator
        .engine
        .launches
        .iter_mut()
        .find(|l| l.of(run, task))
    {
        launch.later.push(words.to_string());
        return true;
    }
    let Some(session) = open_session(app, run, task) else {
        return false;
    };
    // Each session's chat sends only its own queue.
    let compose = &mut app.chat.ensure(session).compose;
    let pending = &mut compose.pending;
    // Words that still wait go together, as one prompt.
    let held = pending
        .iter_mut()
        .find(|item| item.session == session && item.send_at.is_none());
    match held {
        Some(item) if item.text.contains(words) => {}
        Some(item) => item.text = format!("{}\n\n{words}", item.text),
        None => compose.queue(session, words.to_string(), None),
    }
    true
}

/// Ends the sessions of a task, or the Orchestrator's own.
pub(super) fn end_session(app: &mut App, run: &str, task: Option<&str>) {
    launch::cancel(app, run, task);
    app.orchestrator
        .engine
        .held
        .remove(&(run.to_string(), task.map(str::to_string)));
    if let Some(session) = open_session(app, run, task) {
        if let Some(chat) = app.chat.of_mut(session) {
            chat.compose.pending.retain(|item| item.session != session);
        }
        app.send(Message::Kill { session });
        // Dawsha ended it, so its pane goes too; the Orchestrator's own stays, with the run's page.
        let at = app.panes.iter().position(|p| p.snapshot.session == session);
        if let Some(at) = at.filter(|_| task.is_some()) {
            crate::app::panes::remove_pane(app, at);
        }
    }
}

/// Starts what an approved run may start now, and looks at finished work that nothing looks at.
pub(super) fn advance(app: &mut App, id: &str) -> Task<Msg> {
    let engine = &app.orchestrator.engine;
    if !app.settings.orchestrator.enabled || !engine.recovered {
        return Task::none();
    }
    let settled = factory::settle(app, id);
    let Some(run) = run_of(app, id) else {
        return settled;
    };
    if run.state != RunState::Working {
        return settled;
    }
    let mut tasks: Vec<Task<Msg>> = schedule::startable(&run, now_ms())
        .into_iter()
        .map(|task| launch::start_task(app, id, &task, None))
        .collect();
    tasks.push(settled);
    for task in run.tasks.iter().filter(|t| t.state == TaskState::Checking) {
        let key = (run.id.clone(), task.id.clone());
        let engine = &app.orchestrator.engine;
        let idle = !engine.jobs.contains(&key) && !engine.reviews.contains_key(&key);
        if !idle || finish::waits_for_person(&run, &task.id) {
            continue;
        }
        match task.role {
            // Nothing of theirs is checked, committed or merged.
            Role::Break | Role::Weed => tasks.push(factory::ended(app, id, &task.id, None)),
            // Its agent tries it in the app; the tick follows that.
            _ if task.trying == Trying::Now => {}
            _ => tasks.push(finish::inspect(app, id, &task.id)),
        }
    }
    Task::batch(tasks)
}
