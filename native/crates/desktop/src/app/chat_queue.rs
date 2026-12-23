//! Messages Dawsha keeps until their agent can take them. Each waits for its own session, whatever is on screen. They
//! live as long as the window, as in the released app.

use super::chat_view::confirm::Confirm;
use super::{position, App, Msg};
use crate::chat_compose::{detect_terminal_menu, limit_of, read_ask, screen_tail, SCREEN_ROWS};
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use dawsha_status::rules::RuleState;
use iced::Task;
use std::time::{Duration, Instant};

/// After a kept message goes in, the agent gets this long to start working before the next one.
const RELEASE_GAP: Duration = Duration::from_secs(3);

/// Whether the pane at `at` can take a typed message and Enter now.
fn can_take(app: &App, at: usize, now_ms: i64) -> bool {
    let pane = &app.panes[at];
    let status = pane
        .agent_session
        .as_ref()
        .and_then(|id| app.live.statuses.get(id));
    pane.activity != Some(RuleState::Working)
        && pane.mine.snooze.is_none()
        && !super::pr_watch::asks_approval(pane)
        && super::pr_watch::refusal_of(pane).is_none()
        && !super::chat::starting(pane)
        && !detect_terminal_menu(&screen_tail(&pane.reading_lines(), SCREEN_ROWS))
        && read_ask(&screen_tail(&pane.reading_lines(), SCREEN_ROWS)).is_none()
        && limit_of(status, now_ms).is_none()
}

/// Drops what was kept for a session that has ended, and says so.
fn drop_ended(app: &mut App, session: SessionId) {
    let before = app.chat.compose.pending.len();
    app.chat
        .compose
        .pending
        .retain(|item| item.session != session);
    let count = before - app.chat.compose.pending.len();
    let name = position(app, session).map(|at| app.panes[at].name.clone());
    app.status = format!(
        "{} ended. {count} queued message{} not sent.",
        name.as_deref().unwrap_or("The session"),
        if count == 1 { " was" } else { "s were" }
    );
}

/// Types the first due message of every session that can take one.
pub(super) fn release(app: &mut App, now: Instant, now_ms: i64) -> Task<Msg> {
    let mut sessions: Vec<SessionId> = app.chat.compose.pending.iter().map(|p| p.session).collect();
    sessions.sort_unstable_by_key(|session| session.0);
    sessions.dedup();
    let mut tasks = Vec::new();
    // A box that is no longer there can't be watched.
    let gone = app.chat.view.confirm.as_ref().is_some_and(|confirm| {
        position(app, confirm.session).is_none_or(|at| app.panes[at].ended())
    });
    if gone {
        app.chat.view.confirm = None;
    }
    for session in sessions {
        let Some(at) = position(app, session).filter(|at| !app.panes[*at].ended()) else {
            drop_ended(app, session);
            continue;
        };
        let cooling = app
            .chat
            .compose
            .released_at
            .get(&session)
            .is_some_and(|at| now.duration_since(*at) < RELEASE_GAP);
        let codex = app.panes[at].kind == Kind::Codex;
        // One message is watched at a time: Codex waits for any, others for their own.
        let unfinished = app
            .chat
            .view
            .confirm
            .as_ref()
            .is_some_and(|confirm| codex || confirm.session == session);
        if cooling || unfinished || !can_take(app, at, now_ms) {
            continue;
        }
        let Some(id) = app.chat.compose.due(session, now_ms) else {
            continue;
        };
        let Some(index) = app.chat.compose.pending.iter().position(|p| p.id == id) else {
            continue;
        };
        let text = app.chat.compose.pending[index].text.clone();
        app.chat.compose.released_at.insert(session, now);
        if let Some(refusal) = super::pr_watch::refusal_of(&app.panes[at]) {
            app.status = refusal;
        } else if super::chat::type_message(app, session, &text).is_some() {
            app.chat.compose.pending.remove(index);
            super::chat_sent::note(app, session, &text);
            if codex {
                app.chat.view.confirm = Some(Confirm::new(session, text.clone()));
            }
            tasks.push(super::turns::snapshot_then_submit(
                app,
                session,
                app.panes[at].kind,
                &text,
            ));
        }
    }
    Task::batch(tasks)
}
