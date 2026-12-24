//! A message that was just typed into the agent is shown as "Sending…" until the agent's own log has it.

use super::App;
use dawsha_core::ids::SessionId;
use std::time::{Duration, Instant};

/// With the agent idle, a message the log still lacks after this long is not coming.
const GIVE_UP: Duration = Duration::from_secs(15);

/// A message typed into its agent that the log does not show yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub session: SessionId,
    pub text: String,
    at: Instant,
    /// How many equal messages the log must hold before this one is among them.
    settles_at: usize,
}

impl Sent {
    /// When it went in.
    pub fn at(&self) -> Instant {
        self.at
    }
}

fn same(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

/// How often the log holds this message of the user.
fn logged(app: &App, session: SessionId, text: &str) -> usize {
    app.chat
        .stretches
        .iter()
        .filter(|stretch| stretch.session == session)
        .flat_map(|stretch| &stretch.turns)
        .filter(|turn| turn.role == "user" && same(&turn.text, text))
        .count()
}

/// Notes a message that just went in. A slash command or a shell line never reaches the log as written.
pub(super) fn note(app: &mut App, session: SessionId, text: &str) {
    let text = text.trim();
    if text.is_empty() || text.starts_with(['/', '!']) {
        return;
    }
    let earlier = app
        .chat
        .compose
        .sent
        .iter()
        .filter(|sent| sent.session == session && same(&sent.text, text))
        .count();
    let settles_at = logged(app, session, text) + earlier + 1;
    app.chat.compose.sent.push(Sent {
        session,
        text: text.to_string(),
        at: Instant::now(),
        settles_at,
    });
}

/// Lets go of the messages the log now shows, and of those that are not coming.
pub(super) fn settle(app: &mut App, now: Instant) {
    if app.chat.compose.sent.is_empty() {
        return;
    }
    let sent = std::mem::take(&mut app.chat.compose.sent);
    let logged: Vec<bool> = sent
        .iter()
        .map(|item| logged(app, item.session, &item.text) >= item.settles_at)
        .collect();
    let left = sent
        .iter()
        .enumerate()
        .filter(|(at, item)| {
            // The log keeps the order: once it has a later message, an earlier one was refused or taken back.
            let passed = sent
                .iter()
                .zip(&logged)
                .skip(*at)
                .any(|(later, logged)| *logged && later.session == item.session);
            let waits = now.saturating_duration_since(item.at) < GIVE_UP
                || super::chat_view::working(app, item.session);
            waits && !passed
        })
        .map(|(_, item)| item.clone())
        .collect();
    app.chat.compose.sent = left;
}
