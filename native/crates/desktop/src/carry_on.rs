//! Which sessions a usage limit stopped, and when each may be typed into again. Nothing here is saved, draws or types.

use dawsha_core::ids::SessionId;
use std::collections::{HashMap, HashSet};

/// How long after the reset the message goes in.
pub const MARGIN_MS: i64 = 60_000;
/// How long an agent gets to redraw after its menu was closed.
const REDRAW_MS: i64 = 3_000;
/// After this many messages with no work from the agent in between, nothing more is sent.
pub const TRIES_MAX: u8 = 3;
/// The sessions this far from their reset keep the PC awake.
pub const AWAKE_WITHIN_MS: i64 = 6 * 3_600_000;
pub const MESSAGE: &str = "continue";

/// What a session's log says when a usage limit is the last thing in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stop {
    pub resets_at: Option<i64>,
    /// The agent answered or ran something after the last message to it.
    pub worked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Armed {
    Yes,
    No,
    GaveUp,
}

/// What a session shows now, read just before typing and again before Enter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Facts {
    pub same_agent: bool,
    pub ended: bool,
    pub working: bool,
    pub approval: bool,
    pub menu: bool,
    pub typed: bool,
    /// Scrolled back or snoozed, so its screen is not the one to type into.
    pub away: bool,
}

/// Why nothing may be sent, or None when it may.
pub fn blocker(facts: Facts) -> Option<&'static str> {
    [
        (facts.ended, "it has ended"),
        (!facts.same_agent, "another conversation is open in it"),
        (facts.working, "it is already working"),
        (facts.away, "it is scrolled back or snoozed"),
        (facts.approval, "it is asking for approval"),
        (facts.menu, "a menu or a question is on screen"),
        (facts.typed, "there is typed text in it"),
    ]
    .into_iter()
    .find_map(|(blocks, why)| blocks.then_some(why))
}

#[derive(Debug)]
struct Wait {
    agent: String,
    resets_at: i64,
    /// Set once the text is in and only Enter is left.
    ticket: Option<u64>,
    /// When the agent's own limit menu was closed, which is done once.
    menu_closed: Option<i64>,
}

#[derive(Debug, Default)]
pub struct CarryOn {
    waits: HashMap<SessionId, Wait>,
    /// The reset each conversation was last dealt with for, so one limit gets one message.
    handled: HashMap<String, i64>,
    tries: HashMap<String, u8>,
    next_ticket: u64,
}

impl CarryOn {
    pub fn arm(
        &mut self,
        session: SessionId,
        agent: &str,
        resets_at: i64,
        worked: bool,
        now_ms: i64,
    ) -> Armed {
        if resets_at <= now_ms || self.handled.get(agent) == Some(&resets_at) {
            return Armed::No;
        }
        if worked {
            self.tries.remove(agent);
        }
        if self.tries.get(agent).is_some_and(|n| *n >= TRIES_MAX) {
            self.handled.insert(agent.into(), resets_at);
            self.waits.remove(&session);
            return Armed::GaveUp;
        }
        let wait = Wait {
            agent: agent.into(),
            resets_at,
            ticket: None,
            menu_closed: None,
        };
        self.waits.insert(session, wait);
        Armed::Yes
    }

    /// The reset a session still waits for.
    pub fn waiting_until(&self, session: SessionId) -> Option<i64> {
        self.waits
            .get(&session)
            .filter(|wait| wait.ticket.is_none())
            .map(|wait| wait.resets_at)
    }

    /// The sessions whose message is not typed yet, with the conversation each waits for.
    pub fn waiting(&self) -> Vec<(SessionId, String)> {
        self.waits
            .iter()
            .filter(|(_, wait)| wait.ticket.is_none())
            .map(|(session, wait)| (*session, wait.agent.clone()))
            .collect()
    }

    pub fn due(&self, now_ms: i64) -> Vec<SessionId> {
        let mut due: Vec<SessionId> = self
            .waits
            .iter()
            .filter(|(_, wait)| wait.ticket.is_none())
            .filter(|(_, wait)| now_ms >= wait.resets_at.saturating_add(MARGIN_MS))
            .filter(|(_, wait)| wait.menu_closed.is_none_or(|at| now_ms >= at + REDRAW_MS))
            .map(|(session, _)| *session)
            .collect();
        due.sort_unstable_by_key(|session| session.0);
        due
    }

    /// Whether the agent's limit menu may be closed now: once for each wait.
    pub fn close_menu(&mut self, session: SessionId, now_ms: i64) -> bool {
        match self.waits.get_mut(&session) {
            Some(wait) if wait.menu_closed.is_none() => {
                wait.menu_closed = Some(now_ms);
                true
            }
            _ => false,
        }
    }

    /// The reset each conversation was last dealt with for.
    pub fn handled(&self) -> &HashMap<String, i64> {
        &self.handled
    }

    pub fn set_handled(&mut self, handled: HashMap<String, i64>) {
        self.handled = handled;
    }

    pub fn soon(&self, now_ms: i64) -> bool {
        self.waits
            .values()
            .any(|wait| wait.resets_at.saturating_sub(now_ms) < AWAKE_WITHIN_MS)
    }

    /// The limit is over with for this session: the person called it off, or something else went ahead.
    /// True when the text was already typed and only Enter was left.
    pub fn cancel(&mut self, session: SessionId) -> bool {
        let Some(wait) = self.waits.remove(&session) else {
            return false;
        };
        self.handled.insert(wait.agent, wait.resets_at);
        wait.ticket.is_some()
    }

    /// As [`Self::cancel`], and the limit counts as dealt with even when nothing waited for it.
    pub fn done_with(&mut self, session: SessionId, agent: &str, resets_at: i64) {
        self.waits.remove(&session);
        self.handled.insert(agent.into(), resets_at);
    }

    /// The person took over, so earlier tries no longer count.
    pub fn person_typed(&mut self, session: SessionId, agent: Option<&str>) -> bool {
        if let Some(agent) = agent {
            self.tries.remove(agent);
        }
        self.cancel(session)
    }

    /// The log moved on, or the session is gone.
    pub fn forget(&mut self, session: SessionId) {
        if self.waiting_until(session).is_some() {
            self.waits.remove(&session);
        }
    }

    /// The text went in. The ticket comes back with the Enter.
    pub fn typed(&mut self, session: SessionId) -> Option<u64> {
        self.next_ticket += 1;
        let wait = self.waits.get_mut(&session)?;
        wait.ticket = Some(self.next_ticket);
        self.handled.insert(wait.agent.clone(), wait.resets_at);
        *self.tries.entry(wait.agent.clone()).or_default() += 1;
        Some(self.next_ticket)
    }

    /// The conversation to press Enter in, unless it was called off since.
    pub fn take_typed(&mut self, session: SessionId, ticket: u64) -> Option<String> {
        if self.waits.get(&session)?.ticket != Some(ticket) {
            return None;
        }
        self.waits.remove(&session).map(|wait| wait.agent)
    }

    /// Drops everything that waits, without marking it dealt with.
    pub fn clear(&mut self) {
        self.waits.clear();
    }

    /// Lets go of the sessions that are no longer open.
    pub fn keep(&mut self, open: &HashSet<SessionId>) {
        self.waits.retain(|session, _| open.contains(session));
    }
}

/// Whether `tail` ends in the menu Claude Code itself opens at a usage limit. Closing it chooses nothing.
pub fn is_limit_menu(tail: &str) -> bool {
    let choices = [
        "stop and wait for limit to reset",
        "wait here, then continue automatically",
    ];
    let lower = tail.to_lowercase();
    choices.iter().any(|choice| lower.contains(choice))
        && crate::chat_compose::detect_terminal_menu(tail)
}
