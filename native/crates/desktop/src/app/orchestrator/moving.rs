//! A task at its usage limit goes on with another agent, in the same worktree.

use super::change::{change, end_session, run_of};
use super::{launch, tools};
use crate::app::{App, Msg};
use dawsha_orchestrator::moves::{self, Moved};
use iced::Task;

/// Ends the old agent's session, which Dawsha started for this task, and starts the new one. Nothing happens unless the
/// task still waits for that limit.
pub(in crate::app) fn move_task(app: &mut App, id: &str, to: Moved) -> Task<Msg> {
    let Some(next) = run_of(app, id).and_then(|run| moves::moved(&run, to.clone())) else {
        return Task::none();
    };
    let task = to.task;
    keep_queued(app, id, &task);
    end_session(app, id, Some(&task));
    tools::release(app, id, Some(&task));
    app.orchestrator
        .engine
        .watches
        .remove(&(id.to_string(), task.clone()));
    change(app, id, |_| next);
    launch::start_task(app, id, &task, None)
}

/// Holds what waits in the old session's queue, which ending it would drop, for the new session.
fn keep_queued(app: &mut App, id: &str, task: &str) {
    let Some(session) = app.orchestrator.session_of(id, Some(task)) else {
        return;
    };
    let Some(chat) = app.chat.of(session) else {
        return;
    };
    let queued: Vec<_> = chat
        .compose
        .pending
        .iter()
        .filter(|item| item.session == session)
        .map(|item| (item.text.clone(), item.send_at))
        .collect();
    let key = (id.to_string(), task.to_string());
    let carried = &mut app.orchestrator.engine.carried;
    carried.entry(key).or_default().extend(queued);
}
