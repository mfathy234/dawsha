//! Codex can leave a message in its box after Enter, and the next one is then glued onto it. The box is watched
//! until it is empty, and the key Codex asks for is pressed a few times at most.

use crate::app::{pr_watch, App};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;

const CHECK_MS: i64 = 700;
const MAX_PRESSES: u32 = 3;
const MAX_CHECKS: u32 = 50;
const SCREEN_ROWS: usize = 30;
const MATCH_CHARS: usize = 24;

#[derive(Debug, Clone)]
pub struct Confirm {
    pub session: SessionId,
    pub text: String,
    presses: u32,
    checks: u32,
    /// When to look next; None until Enter was pressed.
    due: Option<i64>,
}

impl Confirm {
    pub fn new(session: SessionId, text: String) -> Self {
        Self {
            session,
            text,
            presses: 1,
            checks: 0,
            due: None,
        }
    }
}

/// Starts watching once the Enter for this session has been pressed.
pub(in crate::app) fn entered(app: &mut App, session: SessionId) {
    let now = crate::services::now_millis();
    if let Some(confirm) = app.chat.view.confirm.as_mut() {
        if confirm.session == session {
            confirm.due = Some(now + CHECK_MS);
        }
    }
}

fn squash(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Whether the agent's input box, the last prompt line and what wraps below it, still holds the message.
pub fn composer_holds(screen: &[String], message: &str) -> bool {
    let mark = |c: char| matches!(c, '\u{203a}' | '\u{276f}' | '>');
    let Some(at) = screen.iter().rposition(|line| line.contains(mark)) else {
        return false;
    };
    let held = squash(&screen[at..].join("\n").replacen(mark, "", 1));
    let start: String = squash(message).chars().take(MATCH_CHARS).collect();
    !start.is_empty() && held.contains(&start)
}

/// The key that sends what is in the box: none while Codex holds it until it has started, Tab when it offers to queue.
pub fn submit_key(screen: &str) -> Option<u8> {
    let flat = squash(screen).to_lowercase();
    if flat.contains("waitingforstartup") {
        None
    } else if flat.contains("tabtoqueue") {
        Some(b'\t')
    } else {
        Some(b'\r')
    }
}

pub(super) fn check(app: &mut App, now: i64) {
    let Some(mut confirm) = app.chat.view.confirm.clone() else {
        return;
    };
    if !confirm.due.is_some_and(|due| now >= due) {
        return;
    }
    app.chat.view.confirm = None;
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == confirm.session && !pane.ended())
    else {
        return;
    };
    let lines = &pane.snapshot.lines;
    let screen = &lines[lines.len().saturating_sub(SCREEN_ROWS)..];
    // Never a key while the agent asks for something: it would answer the question.
    if pr_watch::asks_now(pane) || !composer_holds(screen, &confirm.text) {
        return;
    }
    if let Some(key) = submit_key(&screen.join("\n")) {
        app.send(Message::Input {
            session: confirm.session,
            bytes: vec![key],
        });
        confirm.presses += 1;
    }
    confirm.checks += 1;
    if confirm.presses <= MAX_PRESSES && confirm.checks < MAX_CHECKS {
        confirm.due = Some(now + CHECK_MS);
        app.chat.view.confirm = Some(confirm);
    }
}
