//! Keeps each agent pane's session up to date, about every two seconds, off the window's thread. A scan that is still
//! running is not started again.

use super::{position, App, Msg};
use crate::pane_session::{resolve, terms_of, Homes};
use dawsha_core::ids::SessionId;
use iced::Task;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How often the panes' agent sessions are matched.
const SESSION_SCAN_EVERY: Duration = Duration::from_secs(2);

/// Starts a match of the agent panes when one is due and none is running.
pub(super) fn scan_sessions(app: &mut App) -> Task<Msg> {
    let due = app
        .last_session_scan
        .is_none_or(|t| t.elapsed() >= SESSION_SCAN_EVERY);
    if app.session_scan_running || !due {
        return Task::none();
    }
    let terms = terms_of(&app.panes);
    if terms.is_empty() {
        return Task::none();
    }
    app.last_session_scan = Some(Instant::now());
    app.session_scan_running = true;
    crate::work::perform(
        async move { resolve(&terms, &Homes::from_env(), now_millis()) },
        Msg::PaneSessions,
    )
}

/// The match finished: each pane that matched keeps the session it was matched to.
pub(super) fn sessions_found(app: &mut App, found: Vec<(SessionId, String)>) -> iced::Task<Msg> {
    app.session_scan_running = false;
    release_taken(app, &found);
    for (session, agent_session) in found {
        if let Some(i) = position(app, session) {
            let pane = &app.panes[i];
            // Claude still asks whether to copy it: the conversation is the other account's.
            if pane.copied_from.as_ref() == Some(&agent_session) {
                continue;
            }
            if pane.agent_session.as_ref() != Some(&agent_session) {
                app.panes[i].agent_session = Some(agent_session);
                read_again(app, session);
                super::care::matched(app, i);
            }
        }
    }
    super::own_account::remember(app);
    let tracked = app
        .panes
        .iter()
        .filter(|pane| pane.kind == crate::pane::Kind::Claude)
        .filter_map(|pane| pane.agent_session.clone())
        .collect();
    super::ops::track(app, tracked)
}

/// A pane gives up a session that was just matched to another pane, so one chat never shows in two.
fn release_taken(app: &mut App, found: &[(SessionId, String)]) {
    let taken: Vec<SessionId> = app
        .panes
        .iter()
        .filter(|pane| !pane.ended())
        .filter(|pane| {
            let own = pane.snapshot.session;
            let theirs = |(of, id): &(SessionId, String)| {
                Some(id) == pane.agent_session.as_ref() && *of != own
            };
            found.iter().any(theirs) && !found.iter().any(|(of, _)| *of == own)
        })
        .map(|pane| pane.snapshot.session)
        .collect();
    for session in taken {
        if let Some(i) = position(app, session) {
            app.panes[i].agent_session = None;
            read_again(app, session);
        }
    }
}

/// The pane's chat shows another log from now on, so it is read at once.
fn read_again(app: &mut App, session: SessionId) {
    if let Some(chat) = app.chat.of_mut(session) {
        chat.loaded_at = None;
    }
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}
