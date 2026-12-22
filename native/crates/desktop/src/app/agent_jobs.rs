//! Moving the waiting commands on: the tick, and what each stage of a command does next.

use super::agent::{allowed, push, OFF_HINT};
use super::agent_panes::{read_state, screen_of};
use super::agent_state::{Job, Stage};
use super::{agent_open, agent_send, App, Msg};
use crate::agent_control::approvals::Decision;
use crate::agent_control::reply::{err, ok};
use dawsha_core::ids::SessionId;
use iced::Task;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(100);

/// Keeps the supervisor's answer for the read that asked for it.
pub(super) fn tail(app: &mut App, request: u64, text: &str) {
    let wanted =
        app.control.jobs.iter().any(
            |job| matches!(&job.stage, Stage::Tail { request: asked, .. } if *asked == request),
        );
    if wanted {
        app.control.tails.insert(request, text.to_string());
    }
}

/// Moves every waiting command on. Costs one check of the clock when there is none.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app.control.jobs.is_empty() || app.control.next_poll.is_some_and(|at| now < at) {
        return Task::none();
    }
    app.control.next_poll = Some(now + POLL);
    step(app, now)
}

/// One step of every command, whatever the clock of the last one.
pub fn step(app: &mut App, now: Instant) -> Task<Msg> {
    app.control.broker.expire(now);
    // One at a time, so the pane limit sees every command still waiting.
    let waiting: Vec<u64> = app.control.jobs.iter().map(|job| job.id).collect();
    let mut tasks = Vec::with_capacity(waiting.len());
    for id in waiting {
        if let Some(at) = app.control.jobs.iter().position(|job| job.id == id) {
            let job = app.control.jobs.remove(at);
            tasks.push(advance(app, job, now));
        }
    }
    Task::batch(tasks)
}

fn alive(app: &App, session: SessionId) -> bool {
    app.panes
        .iter()
        .any(|pane| pane.snapshot.session == session && !pane.ended())
}

fn advance(app: &mut App, mut job: Job, now: Instant) -> Task<Msg> {
    if !alive(app, job.caller.session) {
        job.finish(&err("not_found", "Your own pane is no longer open."));
        return Task::none();
    }
    // Turning control off stops whatever has not acted yet.
    if !app.settings.agent_status.control && !matches!(job.stage, Stage::Waiting { .. }) {
        job.finish(&err("agent_control_off", OFF_HINT));
        return Task::none();
    }
    let stage = std::mem::replace(&mut job.stage, Stage::Idle);
    match stage {
        Stage::Idle => Task::none(),
        Stage::Folder(spec) => push(app, job, Stage::Folder(spec)),
        Stage::Approval { request, then } => match app.control.broker.take(request) {
            None => push(app, job, Stage::Approval { request, then }),
            Some(Decision::Once | Decision::Always) => allowed(app, job, then),
            Some(Decision::Deny) => {
                job.finish(&err(
                    "approval_denied",
                    "The person said no. Do not retry the same action.",
                ));
                Task::none()
            }
            Some(Decision::Timeout) => {
                job.finish(&err(
                    "approval_timeout",
                    "The person did not answer in 2 minutes.",
                ));
                Task::none()
            }
        },
        Stage::Submit { send, at } => agent_send::submit(app, job, send, at, now),
        Stage::Starting { send, flow } => agent_send::started(app, job, send, flow, now),
        Stage::Waiting { target, flow, sent } => match flow.step(read_state(app, target), now) {
            None => push(app, job, Stage::Waiting { target, flow, sent }),
            Some(mut envelope) => {
                if sent {
                    if let Some(result) = envelope.get_mut("result").and_then(Value::as_object_mut)
                    {
                        result.insert("sent".into(), Value::Bool(true));
                    }
                }
                job.finish(&envelope);
                Task::none()
            }
        },
        Stage::Spawned {
            spec,
            command,
            deadline,
        } => {
            if now < deadline {
                return push(
                    app,
                    job,
                    Stage::Spawned {
                        spec,
                        command,
                        deadline,
                    },
                );
            }
            job.finish(&err(
                "agent_not_ready",
                "The new pane did not appear after 30 s.",
            ));
            Task::none()
        }
        Stage::Readying {
            spec,
            target,
            deadline,
        } => agent_open::ready(app, job, spec, target, deadline, now),
        Stage::Tail {
            request,
            target,
            lines,
            deadline,
        } => {
            let text = match app.control.tails.remove(&request) {
                Some(text) => text,
                None if now < deadline => {
                    return push(
                        app,
                        job,
                        Stage::Tail {
                            request,
                            target,
                            lines,
                            deadline,
                        },
                    )
                }
                None => screen_of(app, target, lines),
            };
            let text = app.agents.host.lock().panes.redact(&text);
            let state = read_state(app, target).word();
            job.finish(&ok(
                json!({ "id": target.0.to_string(), "state": state, "text": text }),
            ));
            Task::none()
        }
    }
}
