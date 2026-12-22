//! Keeps each agent pane's session up to date, about every two seconds, off the window's thread. A scan that is still
//! running is not started again.

use super::{position, App, Msg};
use crate::pane_session::{resolve, terms_of, Homes};
use dawsha_agents::scan::Resumable;
use dawsha_core::ids::SessionId;
use iced::Task;
use std::collections::HashSet;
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
    Task::perform(
        async move { resolve(&terms, &Homes::from_env(), now_millis()) },
        Msg::PaneSessions,
    )
}

/// The match finished: each pane that matched keeps the session it was matched to.
pub(super) fn sessions_found(app: &mut App, found: Vec<(SessionId, String)>) -> iced::Task<Msg> {
    app.session_scan_running = false;
    for (session, agent_session) in found {
        if let Some(i) = position(app, session) {
            app.panes[i].agent_session = Some(agent_session);
        }
    }
    let tracked = app
        .panes
        .iter()
        .filter(|pane| pane.kind == crate::pane::Kind::Claude)
        .filter_map(|pane| pane.agent_session.clone())
        .collect();
    super::ops::track(app, tracked)
}

/// The saved sessions that no pane is running now, so Resume does not open one twice.
pub(super) fn without_open(app: &App, list: Vec<Resumable>) -> Vec<Resumable> {
    let open: HashSet<&str> = app
        .panes
        .iter()
        .filter_map(|pane| pane.agent_session.as_deref())
        .collect();
    list.into_iter()
        .filter(|session| !open.contains(session.id.as_str()))
        .collect()
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}
