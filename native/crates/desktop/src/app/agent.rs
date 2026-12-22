//! `dawsha agent` in the window: the checks every request passes, what is asked of the person, and the steps that read
//! screens, open panes and type. Nothing here waits: a command that takes time is a job that moves on the tick.

use super::agent_jobs::step;
use super::agent_panes::{label_of, scope_of, session_entries};
use super::{agent_open, agent_send, App, Msg};
use crate::agent_control::approvals::{Answer, Ask, AskKind, Broker, Decision};
use crate::agent_control::args::{parse_agent_args, Action};
use crate::agent_control::flows::{StartedFlow, WaitFlow};
use crate::agent_control::reply::{err, ok, render};
use crate::agent_control::rules::{can_read_without_asking, Bucket, RateLimiter};
use crate::pane_secrets::{Identity, NO_SECRET};
use dawsha_cli::{Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::Task;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const BAD_SECRET_LOG: Duration = Duration::from_secs(60);
const TAIL_WAIT: Duration = Duration::from_secs(5);
pub(super) const OFF_HINT: &str = "Agent control is off. The person using Dawsha can turn it on in Settings > Agent status > Agents controlling Dawsha.";
/// The text `dawsha agent skill` prints.
const SKILL: &str = include_str!("../../assets/dawsha-skill.md");

/// What an agent asked for, waiting for the person's yes.
pub(super) enum Then {
    Open(agent_open::OpenSpec),
    Send(agent_send::SendSpec),
    Read { target: SessionId, lines: usize },
}

/// Where a command is.
pub(super) enum Stage {
    /// Between two steps of one tick.
    Idle,
    /// The start folder is being checked in the background.
    Folder(agent_open::OpenSpec),
    Approval {
        request: u64,
        then: Then,
    },
    Submit {
        send: agent_send::SendSpec,
        at: Instant,
    },
    Starting {
        send: agent_send::SendSpec,
        flow: StartedFlow,
    },
    Waiting {
        target: SessionId,
        flow: WaitFlow,
        sent: bool,
    },
    Spawned {
        spec: agent_open::OpenSpec,
        command: String,
        deadline: Instant,
    },
    Readying {
        spec: agent_open::OpenSpec,
        target: SessionId,
        deadline: Instant,
    },
    Tail {
        request: u64,
        target: SessionId,
        lines: usize,
        deadline: Instant,
    },
}

/// One command being run for a pane.
pub(super) struct Job {
    pub id: u64,
    pub caller: Identity,
    pub tty: bool,
    pub command: &'static str,
    pub reply: Sender<Reply>,
    pub stage: Stage,
}

/// What the window keeps for agent control.
#[derive(Default)]
pub struct Control {
    pub broker: Broker,
    limiter: RateLimiter,
    pub(super) jobs: Vec<Job>,
    next_job: u64,
    next_tail: u64,
    pub(super) tails: BTreeMap<u64, String>,
    pub(super) next_poll: Option<Instant>,
    last_bad_secret: Option<Instant>,
    /// Names given with `--name`, by pane.
    pub(super) names: BTreeMap<SessionId, String>,
    /// The pane an agent just opened, until the person dismisses the notice.
    pub notice: Option<agent_open::Opened>,
    /// Whether the question before turning agent control on is open.
    pub asking_on: bool,
}

impl Control {
    /// Whether any command is still running.
    pub fn busy(&self) -> bool {
        !self.jobs.is_empty()
    }
}

/// Sends the reply that ends a command.
pub(super) fn answer(reply: &Sender<Reply>, command: Option<&str>, tty: bool, envelope: &Value) {
    let good = envelope.get("ok").and_then(Value::as_bool) == Some(true);
    // A command whose terminal is gone has nobody to tell.
    let _ = reply.send(Reply {
        ok: good,
        exit: i32::from(!good),
        out: render(command, envelope, tty),
    });
}

impl Job {
    pub(super) fn finish(&self, envelope: &Value) {
        answer(&self.reply, Some(self.command), self.tty, envelope);
    }
}

fn enabled_for(app: &App, agent: &str) -> bool {
    let settings = &app.settings.agent_status;
    match agent {
        "claude" => settings.claude,
        "codex" => settings.codex,
        "agy" => settings.agy,
        _ => false,
    }
}

/// Every request passes: control on, a live pane with its secret, an allowed agent, valid arguments, and the rate limit.
pub(crate) fn handle(app: &mut App, request: Request, reply: Sender<Reply>) -> Task<Msg> {
    let tty = request.tty == Some(true);
    let refuse = |envelope: Value| {
        answer(&reply, None, tty, &envelope);
    };
    if !app.settings.agent_status.control {
        refuse(err("agent_control_off", OFF_HINT));
        return Task::none();
    }
    let (caller, lacks) = {
        let shared = app.agents.host.lock();
        let pane = request.pane.as_ref();
        (
            pane.and_then(|p| shared.panes.authenticate(&p.id, &p.token)),
            pane.is_some_and(|p| shared.panes.lacks_secret(&p.id)),
        )
    };
    let Some(caller) = caller else {
        if lacks {
            refuse(err("unauthorized", NO_SECRET));
            return Task::none();
        }
        refuse(err("unauthorized", "Run this from a pane Dawsha started (DAWSHA_ENV=1); this request has no valid pane id and secret."));
        return note_bad_secret(app);
    };
    let name = crate::agent_control::agent_name(caller.agent);
    if !enabled_for(app, caller.agent) {
        refuse(err("agent_not_allowed", format!("{name} is not allowed to control Dawsha. The person can allow it in Settings > Agent status.")));
        let note = format!(
            "{name} pane {}: is not allowed to control Dawsha",
            caller.session.0
        );
        return super::agent_notes::note(app, note);
    }
    match parse_agent_args(request.args.get(1..).unwrap_or_default()) {
        Ok(action) => run(app, action, caller, &request, reply),
        Err(refused) => {
            refuse(err(refused.code, refused.message));
            Task::none()
        }
    }
}

fn note_bad_secret(app: &mut App) -> Task<Msg> {
    let now = Instant::now();
    let control = &mut app.control;
    if control
        .last_bad_secret
        .is_some_and(|last| now.duration_since(last) < BAD_SECRET_LOG)
    {
        return Task::none();
    }
    control.last_bad_secret = Some(now);
    super::agent_notes::note(
        app,
        "A dawsha agent request with a wrong pane secret was refused.".into(),
    )
}

fn run(
    app: &mut App,
    action: Action,
    caller: Identity,
    request: &Request,
    reply: Sender<Reply>,
) -> Task<Msg> {
    let tty = request.tty == Some(true);
    let command = action.name();
    if action == Action::Skill {
        answer(&reply, Some(command), tty, &ok(json!(SKILL)));
        return Task::none();
    }
    let bucket = match action {
        Action::Start { .. } => Bucket::Start,
        Action::Prompt { .. } => Bucket::Prompt,
        _ => Bucket::Other,
    };
    let pane = caller.session.0.to_string();
    if let Err(wait) = app.control.limiter.take(&pane, bucket, Instant::now()) {
        let seconds = wait.as_millis().div_ceil(1000);
        let message =
            format!("Too many {command} requests from this pane. Try again in {seconds} s.");
        answer(&reply, Some(command), tty, &err("rate_limited", message));
        let name = crate::agent_control::agent_name(caller.agent);
        return super::agent_notes::note(
            app,
            format!("{name} pane {pane}: {command} was slowed down (too many requests)"),
        );
    }
    app.control.next_job += 1;
    let job = Job {
        id: app.control.next_job,
        caller,
        tty,
        command,
        reply,
        stage: Stage::Idle,
    };
    match action {
        Action::List => {
            job.finish(&ok(session_entries(app, job.caller.session)));
            Task::none()
        }
        Action::Start {
            agent,
            cwd,
            name,
            prompt,
            focus,
        } => {
            let spec = agent_open::OpenSpec {
                agent,
                folder: String::new(),
                name,
                prompt,
                focus,
            };
            agent_open::check_folder(app, job, spec, cwd, &request.cwd)
        }
        Action::Prompt {
            id,
            text,
            wait,
            timeout_ms,
        } => agent_send::prompt(
            app,
            job,
            &id,
            agent_send::Text {
                text,
                wait,
                timeout_ms,
            },
        ),
        Action::Wait {
            id,
            until,
            timeout_ms,
        } => {
            let Some(target) = agent_session(app, &id) else {
                job.finish(&not_found(&id));
                return Task::none();
            };
            let flow = WaitFlow::new(until, timeout_ms, Instant::now());
            push(
                app,
                job,
                Stage::Waiting {
                    target,
                    flow,
                    sent: false,
                },
            )
        }
        Action::Read { id, lines } => read(app, job, &id, lines),
        Action::Close { id } => agent_open::close(app, job, &id),
        Action::Skill => Task::none(),
    }
}

/// Keeps a command for the next tick.
pub(super) fn push(app: &mut App, mut job: Job, stage: Stage) -> Task<Msg> {
    job.stage = stage;
    app.control.jobs.push(job);
    Task::none()
}

pub(super) fn not_found(id: &str) -> Value {
    err(
        "not_found",
        format!("No session {id}. Run dawsha agent list."),
    )
}

/// The pane with this id, unless it is a shell.
pub(super) fn agent_session(app: &App, id: &str) -> Option<SessionId> {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session.0.to_string() == id && pane.kind.agent().is_some())
        .map(|pane| pane.snapshot.session)
}

/// Asks the person when the setting says so; otherwise, or when Always answers, the thing runs at once.
pub(super) fn ask_or_run(app: &mut App, job: Job, ask: Ask, wanted: bool, then: Then) -> Task<Msg> {
    if !wanted {
        return allowed(app, job, then);
    }
    let title = ask.title();
    match app.control.broker.ask(ask, Instant::now()) {
        Answer::Always => allowed(app, job, then),
        Answer::Pending(request) => {
            let shown = super::agent_notes::request(app, title);
            Task::batch([shown, push(app, job, Stage::Approval { request, then })])
        }
    }
}

pub(super) fn allowed(app: &mut App, job: Job, then: Then) -> Task<Msg> {
    match then {
        Then::Open(spec) => agent_open::open(app, job, spec),
        Then::Send(send) => agent_send::send(app, job, send),
        Then::Read { target, lines } => read_screen(app, job, target, lines),
    }
}

fn read(app: &mut App, job: Job, id: &str, lines: usize) -> Task<Msg> {
    let Some(target) = agent_session(app, id) else {
        job.finish(&not_found(id));
        return Task::none();
    };
    let caller = job.caller.session;
    let (Some(from), Some(to)) = (scope_of(app, caller), scope_of(app, target)) else {
        job.finish(&err("not_found", "Your own pane is no longer open."));
        return Task::none();
    };
    if target == caller || can_read_without_asking(&from, &to) {
        return read_screen(app, job, target, lines);
    }
    let ask = Ask {
        kind: AskKind::Read,
        caller: from.id.clone(),
        caller_label: label_of(app, caller),
        target: Some(to.id.clone()),
        target_label: label_of(app, target),
        target_agent: app
            .panes
            .iter()
            .find(|p| p.snapshot.session == target)
            .and_then(|p| p.kind.agent())
            .unwrap_or("shell")
            .to_string(),
        folder: None,
        text: None,
    };
    let note = format!(
        "{} read the screen of {}",
        ask.caller_label, ask.target_label
    );
    let noted = super::agent_notes::note(app, note);
    Task::batch([
        noted,
        ask_or_run(app, job, ask, true, Then::Read { target, lines }),
    ])
}

/// Asks the supervisor for the pane's recent lines; the answer comes on a later tick.
fn read_screen(app: &mut App, job: Job, target: SessionId, lines: usize) -> Task<Msg> {
    app.control.next_tail += 1;
    let request = app.control.next_tail;
    app.send(Message::ReadTail {
        session: target,
        lines: u32::try_from(lines).unwrap_or(u32::MAX),
        request,
    });
    let deadline = Instant::now() + TAIL_WAIT;
    push(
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

/// The person answered a request shown in a pane.
pub(super) fn decide(app: &mut App, request: u64, decision: Decision) -> Task<Msg> {
    app.control.broker.decide(request, decision);
    step(app, Instant::now())
}

/// A pane that ended: its requests are denied and its limits forgotten.
pub(super) fn pane_gone(app: &mut App, session: SessionId) {
    let id = session.0.to_string();
    app.control.broker.cancel_for(&id);
    app.control.limiter.forget(&id);
    app.control.names.remove(&session);
    if app
        .control
        .notice
        .as_ref()
        .is_some_and(|n| n.pane == session)
    {
        app.control.notice = None;
    }
    app.agents.bridge.forget_pane(&id);
}
