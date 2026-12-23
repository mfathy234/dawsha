//! What the window keeps for `dawsha agent`: the commands on their way, where each stands, and how one is answered.

use super::{agent_open, agent_send};
use crate::agent_control::approvals::Broker;
use crate::agent_control::flows::{StartedFlow, WaitFlow};
use crate::agent_control::reply::render;
use crate::agent_control::rules::RateLimiter;
use crate::pane_secrets::Identity;
use dawsha_cli::Reply;
use dawsha_core::ids::SessionId;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::time::Instant;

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
    pub(super) limiter: RateLimiter,
    pub(super) jobs: Vec<Job>,
    pub(super) next_job: u64,
    pub(super) next_tail: u64,
    pub(super) tails: BTreeMap<u64, String>,
    pub(super) next_poll: Option<Instant>,
    pub(super) last_bad_secret: Option<Instant>,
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
