//! A session that is coming up: its name is saved, then the prompt is pasted and sent.

use super::{at_request, stop, Stage, EXITED, GONE, NOT_READY, NOT_STARTED, NOT_SUBMITTED, TYPED};
use crate::app::automation::keep;
use crate::app::automation::run::Owner;
use crate::app::files::scm::baseline_key;
use crate::app::App;
use dawsha_core::{ids::SessionId, message::Message};
use std::time::Instant;

/// Writes the pane's name into the run or task, once the supervisor has said when it started.
fn name_pane(app: &mut App, at: usize, session: SessionId) {
    let launch = &app.automation.launches[at];
    if launch.named {
        return;
    }
    let owner = launch.owner.clone();
    let Some(key) = app
        .panes
        .iter()
        .find(|p| p.snapshot.session == session)
        .and_then(|p| p.launch.as_ref())
        .map(|l| baseline_key(session, l.started_at))
    else {
        return;
    };
    app.automation.launches[at].named = true;
    keep(app, |a| match &owner {
        Owner::Schedule { id, at } => {
            let run = a
                .schedules_mut()
                .find(|s| &s.id == id)
                .and_then(|s| s.runs.iter_mut().find(|r| r.at == *at));
            if let Some(run) = run {
                run.pane = Some(key);
            }
        }
        Owner::Task(id) => {
            if let Some(task) = a.task_mut(id) {
                task.pane = Some(key);
            }
        }
    });
}

fn paste(app: &mut App, message: Message) {
    app.automation.pasting = true;
    app.send(message);
    app.automation.pasting = false;
}

/// Moves one start on: paste when the agent is ready, then press Enter.
pub(super) fn advance(app: &mut App, request: u64, now: Instant) {
    let Some(at) = at_request(app, request) else {
        return;
    };
    let (session, deadline, typed) = match app.automation.launches[at].stage {
        Stage::Preparing => return,
        Stage::Spawning(deadline) => {
            if now >= deadline {
                stop(app, request, NOT_STARTED);
            }
            return;
        }
        Stage::Waiting(session, deadline) => (session, deadline, false),
        Stage::Typed(session, submit_at) => (session, submit_at, true),
    };
    name_pane(app, at, session);
    let Some(pane) = app.panes.iter().find(|p| p.snapshot.session == session) else {
        if typed || now >= deadline {
            stop(app, request, GONE);
        }
        return;
    };
    if pane.ended() {
        return stop(app, request, EXITED);
    }
    let person = app.automation.typed.contains(&session)
        || (!typed && app.pr_watch.typed.contains(&session));
    if person {
        return stop(app, request, if typed { NOT_SUBMITTED } else { TYPED });
    }
    let kind = pane.kind;
    let open = crate::app::pr_watch::refusal_of(pane).is_none();
    if typed {
        if now < deadline {
            return;
        }
        if !open {
            return stop(app, request, NOT_SUBMITTED);
        }
        app.automation.launches.remove(at);
        paste(
            app,
            Message::Input {
                session,
                bytes: crate::chat::SUBMIT.to_vec(),
            },
        );
        return;
    }
    let tail = crate::app::agent_panes::screen_of(app, session, 30);
    if open && kind.agent().is_some() && crate::agent_control::flows::agent_ready(&tail) {
        let launch = &mut app.automation.launches[at];
        launch.stage = Stage::Typed(session, now + crate::chat::submit_delay(kind));
        let text = launch.prompt.clone();
        paste(app, Message::PasteText { session, text });
    } else if now >= deadline {
        stop(app, request, NOT_READY);
    }
}
