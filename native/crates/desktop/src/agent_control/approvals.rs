//! What the person is asked before an agent acts, and what they answered. A request waits until answered or times out.
//! "Always" covers one caller and one thing until Dawsha restarts or agent control is turned off.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(120);

/// What the agent wants to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskKind {
    Open,
    Prompt,
    Read,
}

/// The question's facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub kind: AskKind,
    pub caller: String,
    pub caller_label: String,
    pub target: Option<String>,
    pub target_label: String,
    pub target_agent: String,
    pub folder: Option<String>,
    pub text: Option<String>,
}

impl Ask {
    /// The sentence that heads the request.
    pub fn title(&self) -> String {
        let (caller, target) = (&self.caller_label, &self.target_label);
        match self.kind {
            AskKind::Open => format!("{caller} wants to open {target}"),
            AskKind::Read => format!("{caller} wants to read {target}'s screen"),
            AskKind::Prompt => format!("{caller} wants to send a prompt to {target}"),
        }
    }

    /// What the Always button allows.
    pub fn always_label(&self) -> String {
        let (caller, target) = (&self.caller_label, &self.target_label);
        match self.kind {
            AskKind::Read => format!("Always allow {caller} to read {target}'s screen"),
            AskKind::Prompt => format!("Always allow {caller} to prompt {target}"),
            AskKind::Open => {
                let agent = crate::agent_control::agent_name(&self.target_agent);
                let folder = self.folder.as_deref().unwrap_or("its folder");
                if self.text.is_some() {
                    format!("Always allow {caller} to prompt {agent} in {folder}")
                } else {
                    format!("Always allow opening {agent} in {folder}")
                }
            }
        }
    }

    /// An open that carries a prompt is its own thing.
    fn key(&self) -> String {
        match self.kind {
            AskKind::Open => format!(
                "{}>open{}>{}>{}",
                self.caller,
                if self.text.is_some() { "+prompt" } else { "" },
                self.target_agent,
                self.folder
                    .as_deref()
                    .unwrap_or_default()
                    .replace('\\', "/")
                    .to_lowercase()
            ),
            kind => format!("{}>{kind:?}>{:?}", self.caller, self.target),
        }
    }
}

/// How a request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Once,
    Always,
    Deny,
    Timeout,
}

/// Whether the person still has to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Always,
    Pending(u64),
}

/// The open requests and the answers not yet collected.
#[derive(Debug, Default)]
pub struct Broker {
    pending: Vec<(u64, Instant, Ask)>,
    settled: HashMap<u64, Decision>,
    always: HashSet<String>,
    next: u64,
}

impl Broker {
    /// Puts a question, unless Always already answers it.
    pub fn ask(&mut self, ask: Ask, now: Instant) -> Answer {
        if self.always.contains(&ask.key()) {
            return Answer::Always;
        }
        self.next += 1;
        self.pending.push((self.next, now + TIMEOUT, ask));
        Answer::Pending(self.next)
    }

    /// The person's answer. A request already settled ignores it.
    pub fn decide(&mut self, id: u64, decision: Decision) {
        let Some(at) = self.pending.iter().position(|(n, ..)| *n == id) else {
            return;
        };
        let (_, _, ask) = self.pending.remove(at);
        if decision == Decision::Always {
            self.always.insert(ask.key());
        }
        self.settled.insert(id, decision);
    }

    /// Collects the answer to a request, once.
    pub fn take(&mut self, id: u64) -> Option<Decision> {
        self.settled.remove(&id)
    }

    /// The requests waiting, oldest first.
    pub fn pending(&self) -> Vec<(u64, &Ask)> {
        self.pending.iter().map(|(id, _, ask)| (*id, ask)).collect()
    }

    fn settle_where(&mut self, decision: Decision, which: impl Fn(&Instant, &Ask) -> bool) {
        let ids: Vec<u64> = self
            .pending
            .iter()
            .filter(|(_, until, ask)| which(until, ask))
            .map(|(id, ..)| *id)
            .collect();
        for id in ids {
            self.decide(id, decision);
        }
    }

    /// Times out what has waited two minutes.
    pub fn expire(&mut self, now: Instant) {
        self.settle_where(Decision::Timeout, |until, _| now >= *until);
    }

    /// A pane that closed can no longer be asked for.
    pub fn cancel_for(&mut self, pane: &str) {
        self.settle_where(Decision::Deny, |_, ask| {
            ask.caller == pane || ask.target.as_deref() == Some(pane)
        });
    }

    /// Forgets every Always and denies what waits.
    pub fn reset(&mut self) {
        self.always.clear();
        self.settle_where(Decision::Deny, |_, _| true);
    }
}
