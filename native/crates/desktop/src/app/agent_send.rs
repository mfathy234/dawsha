//! `dawsha agent prompt`: the guard, the question, typing into the other pane, Enter, and watching it start.

use super::agent::{agent_session, ask_or_run, not_found, push};
use super::agent_panes::{label_of, pane, read_state, screen_of};
use super::agent_state::{Job, Stage, Then};
use super::{App, Msg};
use crate::agent_control::approvals::{Ask, AskKind};
use crate::agent_control::args::Until;
use crate::agent_control::flows::{ReadState, Started, StartedFlow, WaitFlow};
use crate::agent_control::reply::{err, ok};
use crate::chat::{submit_delay, SUBMIT};
use crate::pane::STATUS_TAIL_ROWS;
use crate::prompt_guard;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::Task;
use serde_json::json;
use std::time::Instant;

/// The words to send and whether to wait for the answer.
pub(super) struct Text {
    pub text: String,
    pub wait: bool,
    pub timeout_ms: Option<u64>,
}

/// A prompt on its way to a pane.
pub(super) struct SendSpec {
    pub target: SessionId,
    pub text: Text,
    /// The reply of a `start --prompt`: the new pane's facts, sent once the prompt has started.
    pub opened: Option<serde_json::Value>,
}

/// Why the pane refuses typed text now. An agent driving another never types into an approval, whatever the settings say.
pub(super) fn refusal(app: &App, session: SessionId) -> Option<String> {
    let Some(pane) = pane(app, session) else {
        return Some(prompt_guard::GONE.into());
    };
    let agent = pane.kind.agent().unwrap_or("shell");
    let tail = screen_of(app, session, STATUS_TAIL_ROWS);
    prompt_guard::refusal(
        &label_of(app, session),
        agent,
        pane.ended(),
        read_state(app, session) == ReadState::Needs,
        &tail,
    )
}

pub(super) fn prompt(app: &mut App, job: Job, id: &str, text: Text) -> Task<Msg> {
    let caller = job.caller.session;
    let Some(target) = agent_session(app, id) else {
        let message = if app
            .panes
            .iter()
            .any(|p| p.snapshot.session.0.to_string() == id)
        {
            err("bad_args", "Prompts only go to agent sessions, not shells.")
        } else {
            not_found(id)
        };
        job.finish(&message);
        return Task::none();
    };
    if target == caller {
        job.finish(&err(
            "bad_args",
            "A session cannot send a prompt to itself.",
        ));
        return Task::none();
    }
    let ask = Ask {
        kind: AskKind::Prompt,
        caller: caller.0.to_string(),
        caller_label: label_of(app, caller),
        target: Some(target.0.to_string()),
        target_label: label_of(app, target),
        target_agent: pane(app, target)
            .and_then(|p| p.kind.agent())
            .unwrap_or("shell")
            .to_string(),
        folder: None,
        text: Some(text.text.clone()),
    };
    let wanted = app.settings.agent_status.ask_prompt;
    let spec = SendSpec {
        target,
        text,
        opened: None,
    };
    ask_or_run(app, job, ask, wanted, Then::Send(spec))
}

/// Types the text through the guard; Enter follows after the agent's paste delay.
pub(super) fn send(app: &mut App, job: Job, spec: SendSpec) -> Task<Msg> {
    if let Some(why) = refusal(app, spec.target) {
        job.finish(&err("agent_blocked", why));
        return Task::none();
    }
    let Some(kind) = pane(app, spec.target).map(|p| p.kind) else {
        job.finish(&err("not_found", "That session is gone."));
        return Task::none();
    };
    if spec.text.text.trim().is_empty() {
        job.finish(&err(
            "bad_args",
            "prompt needs the text to send, in quotes.",
        ));
        return Task::none();
    }
    let note = format!(
        "{} sent a prompt to {}",
        label_of(app, job.caller.session),
        label_of(app, spec.target)
    );
    app.send(Message::PasteText {
        session: spec.target,
        text: spec.text.text.clone(),
    });
    let at = Instant::now() + submit_delay(kind);
    let noted = super::agent_notes::note(app, note);
    Task::batch([noted, push(app, job, Stage::Submit { send: spec, at })])
}

/// Presses Enter, unless an approval appeared since the text was typed.
pub(super) fn submit(
    app: &mut App,
    job: Job,
    spec: SendSpec,
    at: Instant,
    now: Instant,
) -> Task<Msg> {
    if now < at {
        return push(app, job, Stage::Submit { send: spec, at });
    }
    if let Some(why) = refusal(app, spec.target) {
        job.finish(&err("agent_blocked", why));
        return Task::none();
    }
    app.send(Message::Input {
        session: spec.target,
        bytes: SUBMIT.to_vec(),
    });
    let flow = StartedFlow::new(now);
    push(app, job, Stage::Starting { send: spec, flow })
}

/// Sees the agent start; with `--wait` the job goes on until it finishes or is blocked.
pub(super) fn started(
    app: &mut App,
    job: Job,
    spec: SendSpec,
    flow: StartedFlow,
    now: Instant,
) -> Task<Msg> {
    let state = match flow.step(read_state(app, spec.target), now) {
        None => return push(app, job, Stage::Starting { send: spec, flow }),
        Some(Started::No(envelope)) => {
            job.finish(&envelope);
            return Task::none();
        }
        Some(Started::Yes(state)) => state,
    };
    if let Some(mut opened) = spec.opened {
        opened["state"] = json!(state.word());
        job.finish(&ok(opened));
        return Task::none();
    }
    if !spec.text.wait {
        job.finish(&ok(json!({ "sent": true, "state": state.word() })));
        return Task::none();
    }
    let flow = WaitFlow::new(Until::Idle, spec.text.timeout_ms, now);
    push(
        app,
        job,
        Stage::Waiting {
            target: spec.target,
            flow,
            sent: true,
        },
    )
}
