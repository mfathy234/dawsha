//! Polls the latest to-do progress of open agent sessions and records newly completed lists.

use super::{App, Msg};
use crate::notify::append_history;
use crate::notify_toast;
use dawsha_chat::todo::Progress;
use dawsha_core::ids::SessionId;
use dawsha_sessions::SessionHomes;
use dawsha_system::NotificationText;
use iced::Task;
use serde_json::json;
use std::path::Path;
use std::time::{Duration, Instant};

/// How often open agent logs are checked for changed to-do lists.
pub const POLL_EVERY: Duration = Duration::from_secs(4);
/// To-do lists watched at once, matching Electron's feed limit.
pub const WATCH_MAX: usize = 32;

/// Starts one bounded read when the next poll is due.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app.todo_feed_running || app.todo_feed_at.is_some_and(|at| now < at) {
        return Task::none();
    }
    app.todo_feed_running = true;
    app.todo_feed_at = Some(now + POLL_EVERY);
    let sessions = app
        .panes
        .iter()
        .filter_map(|pane| {
            super::session::request_for(pane).map(|request| (pane.snapshot.session, request))
        })
        .take(WATCH_MAX)
        .collect::<Vec<_>>();
    let homes = app.locations.sessions.clone();
    Task::perform(
        async move { read(homes, sessions).await },
        Msg::TodoFeedLoaded,
    )
}

async fn read(
    homes: Option<SessionHomes>,
    sessions: Vec<(SessionId, dawsha_timeline::log_tail::LogRequest)>,
) -> Vec<(SessionId, Option<Progress>, Vec<crate::chat_log::PlanLine>)> {
    sessions
        .into_iter()
        .map(|(session, request)| {
            let result = crate::chat_log::read_log(homes.as_ref(), Some(request), None).ok();
            let progress = result
                .as_ref()
                .and_then(|result| result.todo.clone())
                .filter(|todo| todo.total > 0);
            let plan = result.map_or_else(Vec::new, |result| result.plan);
            (session, progress, plan)
        })
        .collect()
}

/// Applies a fresh scan, drops stale sessions and notifies when a to-do list becomes complete.
pub(super) fn loaded(
    app: &mut App,
    rows: Vec<(SessionId, Option<Progress>, Vec<crate::chat_log::PlanLine>)>,
) -> Task<Msg> {
    app.todo_feed_running = false;
    let previous = std::mem::take(&mut app.todo_feed);
    let next = rows
        .iter()
        .filter_map(|(session, progress, _)| progress.clone().map(|value| (*session, value)))
        .collect::<std::collections::HashMap<_, _>>();
    app.todo_plans = rows
        .into_iter()
        .filter(|(_, _, plan)| !plan.is_empty())
        .map(|(session, _, plan)| (session, plan))
        .collect();
    let notices = if app.todo_feed_initialized {
        next.iter()
            .filter(|(session, progress)| {
                all_done(progress)
                    && previous
                        .get(session)
                        .is_some_and(|before| !all_done(before))
                    && app
                        .panes
                        .iter()
                        .position(|pane| pane.snapshot.session == **session)
                        .is_some_and(|index| !app.window_focused || index != app.focused)
            })
            .filter_map(|(session, progress)| {
                app.panes
                    .iter()
                    .find(|pane| pane.snapshot.session == *session)
                    .map(|pane| Notice {
                        session: session.0,
                        title: format!("All {} steps done", progress.total),
                        pane: pane.name.clone(),
                        project: pane
                            .launch
                            .as_ref()
                            .and_then(|launch| {
                                launch
                                    .cwd
                                    .trim_end_matches(['\\', '/'])
                                    .rsplit(['\\', '/'])
                                    .next()
                            })
                            .unwrap_or("")
                            .to_string(),
                    })
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    app.todo_feed = next;
    app.todo_feed_initialized = true;
    if let Some(session) = app.chat.active_session() {
        app.chat.todo = app.todo_feed.get(&session).cloned();
    }
    let Some(folder) = app.notification_folder.clone() else {
        return Task::none();
    };
    if notices.is_empty() || !app.settings.notify_needs {
        return Task::none();
    }
    let sound = app.settings.notification_sound;
    Task::perform(
        async move { deliver(&folder, notices, sound) },
        Msg::Notified,
    )
}

/// The short progress line used by the sidebar and Home.
pub fn progress_line(progress: &Progress) -> String {
    if progress.current.is_empty() {
        format!("To-dos {}/{}", progress.done, progress.total)
    } else {
        format!(
            "To-dos {}/{} · {}",
            progress.done, progress.total, progress.current
        )
    }
}

fn all_done(progress: &Progress) -> bool {
    progress.total > 0 && progress.done == progress.total
}

struct Notice {
    session: u64,
    title: String,
    pane: String,
    project: String,
}

fn deliver(folder: &Path, notices: Vec<Notice>, sound: bool) -> Result<(), String> {
    let mut errors = Vec::new();
    for notice in notices {
        let text = NotificationText {
            title: notice.title.clone(),
            body: notice.pane.clone(),
            attribution: notice.project.clone(),
        };
        if let Err(error) = append_history(folder, |id| {
            json!({
                "id": id,
                "message": format!("{}. {}", notice.title, notice.pane),
                "kind": "done",
                "source": "todo",
                "at": crate::services::now_millis(),
                "read": false,
                "target": {"type": "pane", "paneId": notice.session.to_string()},
                "group": notice.project
            })
        }) {
            errors.push(error);
        }
        if let Err(error) = notify_toast::show(&text, !sound, notice.session, None) {
            errors.push(error);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(" "))
    }
}
