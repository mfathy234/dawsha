//! A start under way, and what the page and the runners hold between ticks.

use crate::app::automation::{Ask, ScheduleDraft, TaskDraft};
use crate::automation::queue::Tracker;
use crate::automation::saved::Agent;
use dawsha_core::ids::SessionId;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Owner {
    Schedule { id: String, at: i64 },
    Task(String),
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Stage {
    Preparing,
    Spawning(Instant),
    Waiting(SessionId, Instant),
    Typed(SessionId, Instant),
}

pub(super) struct Launch {
    pub(super) request: u64,
    pub(super) owner: Owner,
    pub(super) agent: Agent,
    pub(super) prompt: String,
    pub(super) stage: Stage,
    /// The pane's saved name is written.
    pub(super) named: bool,
}

/// What the page and the runners hold between ticks.
#[derive(Default)]
pub struct State {
    /// The Work page shows the Scheduled view.
    pub on_work: bool,
    pub queue_project: Option<String>,
    pub form: Option<ScheduleDraft>,
    pub add: Option<TaskDraft>,
    pub ask: Option<Ask>,
    /// The projects whose queue is running; not kept between starts.
    pub active: BTreeSet<String>,
    pub(super) launches: Vec<Launch>,
    pub(super) trackers: BTreeMap<String, Tracker>,
    /// The sessions the person typed into while a start was under way.
    pub(super) typed: BTreeSet<SessionId>,
    pub(super) pasting: bool,
    pub(super) requests: u64,
    pub(super) checked: Option<i64>,
    pub(super) pumped: Option<Instant>,
    pub(super) first_tick: Option<Instant>,
}

impl State {
    /// Notes what the person types, so a prompt is never pasted into their words. Focus and mouse reports
    /// are not typing.
    pub(crate) fn note_input(&mut self, session: SessionId, bytes: &[u8]) {
        let report = [&b"\x1b[I"[..], b"\x1b[O"].contains(&bytes)
            || bytes.starts_with(b"\x1b[<")
            || bytes.starts_with(b"\x1b[M");
        if !self.pasting && !report && !bytes.is_empty() && !self.launches.is_empty() {
            self.typed.insert(session);
        }
    }

    /// Whether a start of this schedule is under way.
    pub fn starting(&self, schedule: &str) -> bool {
        self.launches
            .iter()
            .any(|l| matches!(&l.owner, Owner::Schedule { id, .. } if id == schedule))
    }

    pub(super) fn launching(&self, task: &str) -> bool {
        self.launches
            .iter()
            .any(|l| matches!(&l.owner, Owner::Task(id) if id == task))
    }

    pub(in crate::app::automation) fn forget_schedule(&mut self, schedule: &str) {
        self.launches
            .retain(|l| !matches!(&l.owner, Owner::Schedule { id, .. } if id == schedule));
    }
}
