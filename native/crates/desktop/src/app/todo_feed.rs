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
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

/// A parsed to-do tail and the file version it came from.
#[derive(Debug, Clone)]
pub struct CachedLog {
    request: dawsha_timeline::log_tail::LogRequest,
    path: std::path::PathBuf,
    size: u64,
    modified: Option<std::time::SystemTime>,
    progress: Option<Progress>,
    plan: Vec<crate::chat_log::PlanLine>,
    /// What the session is about.
    topic: Option<crate::session_title::Topic>,
    /// Whether a command it reported is still running; read once the log has been still for a while.
    busy: Option<bool>,
    /// The pull request the session opened.
    pull: Option<String>,
}

impl CachedLog {
    /// When the log last changed, and whether it shows a command still running.
    pub(super) fn activity(&self) -> (Option<std::time::SystemTime>, bool) {
        (self.modified, self.busy == Some(true))
    }
}

/// Reuses an unchanged log entry without calling `read`, or parses one changed log version.
pub fn read_cached(
    request: dawsha_timeline::log_tail::LogRequest,
    path: std::path::PathBuf,
    size: u64,
    modified: Option<std::time::SystemTime>,
    previous: Option<&CachedLog>,
    read: impl FnOnce(&Path) -> Result<(Option<Progress>, Vec<crate::chat_log::PlanLine>), String>,
) -> Result<CachedLog, String> {
    if let Some(previous) = previous.filter(|previous| {
        previous.request == request
            && previous.path == path
            && previous.size == size
            && previous.modified == modified
    }) {
        return Ok(previous.clone());
    }
    let (progress, plan) = read(&path)?;
    Ok(CachedLog {
        request,
        path,
        size,
        modified,
        progress: progress.filter(|todo| todo.total > 0),
        plan,
        topic: None,
        busy: None,
        pull: None,
    })
}

/// How often open agent logs are checked for changed to-do lists.
pub const POLL_EVERY: Duration = Duration::from_secs(4);
/// The delay while the main window is hidden in the tray.
pub const HIDDEN_POLL_EVERY: Duration = Duration::from_secs(30);

/// Whether a completed list has its own notice: a stopped turn already gets the turn-complete notice.
pub fn should_announce_done(turn_working: bool, window_focused: bool, pane_focused: bool) -> bool {
    turn_working && (!window_focused || !pane_focused)
}
/// To-do lists watched at once, matching Dawsha 1's feed limit.
pub const WATCH_MAX: usize = 32;

/// Starts one bounded read when the next poll is due.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app.todo_feed_running {
        return Task::none();
    }
    let interval = if app.window_visible {
        POLL_EVERY
    } else {
        HIDDEN_POLL_EVERY
    };
    if app.todo_feed_at.is_some_and(|at| now < at) {
        return Task::none();
    }
    app.todo_feed_running = true;
    app.todo_feed_at = Some(now + interval);
    let sessions = app
        .panes
        .iter()
        .filter_map(|pane| {
            super::session::request_for(pane).map(|request| (pane.snapshot.session, request))
        })
        .take(WATCH_MAX)
        .collect::<Vec<_>>();
    let homes = app.locations.sessions.clone();
    let cached = app.todo_cache.clone();
    crate::work::perform(
        async move { read(homes, sessions, cached) },
        Msg::TodoFeedScanned,
    )
}

fn read(
    homes: Option<SessionHomes>,
    sessions: Vec<(SessionId, dawsha_timeline::log_tail::LogRequest)>,
    cached: std::collections::HashMap<SessionId, CachedLog>,
) -> TodoFeedRead {
    let mut locate = homes.clone().map(dawsha_sessions::timeline::log_locator);
    let mut next_cache = std::collections::HashMap::new();
    let codex_names = sessions
        .iter()
        .any(|(_, request)| request.agent == dawsha_timeline::log_tail::LogAgent::Codex)
        .then(|| std::fs::read_to_string(homes.as_ref()?.codex.join("session_index.jsonl")).ok())
        .flatten()
        .map(|index| dawsha_agents::codex::thread_names(&index))
        .unwrap_or_default();
    let rows = sessions
        .into_iter()
        .map(|(session, request)| {
            let loaded = locate
                .as_mut()
                .and_then(|find| find(&request))
                .and_then(|path| {
                    let metadata = std::fs::metadata(&path).ok()?;
                    let size = metadata.len();
                    let modified = metadata.modified().ok();
                    let known = cached.get(&session);
                    let before = known.filter(|known| known.path == path);
                    let mut pull = None;
                    let agent = request.agent;
                    let mut entry = read_cached(
                        request.clone(),
                        path.clone(),
                        size,
                        modified,
                        known,
                        |path| {
                            let text = crate::chat_log::read_tail(path)
                                .map_err(|_| "The log could not be read.".to_string())?;
                            pull = match before {
                                Some(_) => crate::chat_log::opened_pull(agent, &text),
                                None => crate::chat_log::opened_pull_far(agent, path),
                            };
                            Ok(crate::chat_log::todo_in(&text))
                        },
                    )
                    .ok()?;
                    // Only the end of a log is read, so one that has scrolled out of it is kept.
                    if entry.pull.is_none() {
                        entry.pull = pull.or_else(|| before.and_then(|log| log.pull.clone()));
                    }
                    if entry.topic.is_none() {
                        entry.topic = request.session_id.as_deref().and_then(|id| {
                            crate::session_title::read(request.agent, id, &path, size, |id| {
                                codex_names.get(id).cloned()
                            })
                        });
                    }
                    let still = modified
                        .and_then(|at| at.elapsed().ok())
                        .is_some_and(|quiet| quiet >= crate::silence::SILENT_AFTER);
                    if still && entry.busy.is_none() {
                        // A log that cannot be read says nothing about a command.
                        entry.busy = crate::chat_log::read_tail(&path)
                            .ok()
                            .map(|text| crate::silence::command_running(&text));
                    }
                    Some((entry.progress.clone(), entry.plan.clone(), entry))
                });
            match loaded {
                Some((progress, plan, cache)) => {
                    let (progress, plan) =
                        match tasks_of(homes.as_ref(), &cache.request).filter(|t| !t.is_empty()) {
                            Some(tasks) => (crate::chat_log::progress_of(&tasks), tasks),
                            None => (progress, plan),
                        };
                    next_cache.insert(session, cache);
                    (session, progress, plan)
                }
                None => (session, None, Vec::new()),
            }
        })
        .collect();
    TodoFeedRead {
        rows,
        cache: next_cache,
    }
}

/// The task files a Claude session keeps its list in.
fn tasks_of(
    homes: Option<&SessionHomes>,
    request: &dawsha_timeline::log_tail::LogRequest,
) -> Option<Vec<crate::chat_log::PlanLine>> {
    if request.agent != dawsha_timeline::log_tail::LogAgent::Claude {
        return None;
    }
    let tasks =
        dawsha_agents::claude_tasks::read(&homes?.claude_projects, request.session_id.as_deref()?);
    Some(tasks.into_iter().map(Into::into).collect())
}

/// One completed to-do feed poll, including its updated file cache.
#[derive(Debug, Clone)]
pub struct TodoFeedRead {
    pub(super) rows: Vec<(SessionId, Option<Progress>, Vec<crate::chat_log::PlanLine>)>,
    pub(super) cache: std::collections::HashMap<SessionId, CachedLog>,
}

/// The companion celebrates the lists that have just been finished, once for all of them.
fn cheer_finished(
    app: &mut App,
    before: &std::collections::HashMap<SessionId, Progress>,
    now: &std::collections::HashMap<SessionId, Progress>,
) {
    let name = app.panes.iter().find_map(|pane| {
        let session = &pane.snapshot.session;
        let finished = now.get(session).is_some_and(all_done)
            && before.get(session).is_some_and(|was| !all_done(was));
        finished.then(|| pane.name.clone())
    });
    if let Some(name) = name {
        super::pip_life::happened(app, crate::pip_life::PipEvent::ListDone { name });
    }
}

/// Applies a fresh scan, drops stale sessions and notifies when a to-do list becomes complete.
pub(super) fn loaded(
    app: &mut App,
    rows: Vec<(SessionId, Option<Progress>, Vec<crate::chat_log::PlanLine>)>,
) -> Task<Msg> {
    app.todo_feed_running = false;
    let rows = super::session_tools::over_logs(app, rows);
    name_by_topic(app);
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
    if app.todo_feed_initialized {
        cheer_finished(app, &previous, &next);
    }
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
                        .is_some_and(|index| {
                            let pane = &app.panes[index];
                            should_announce_done(
                                pane.activity == Some(dawsha_status::rules::RuleState::Working),
                                app.window_focused,
                                app.watched() == Some(index),
                            )
                        })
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
    let stuck = stalled(app, &next);
    app.todo_feed = next;
    app.todo_feed_initialized = true;
    if let Some(session) = app.chat.active_session() {
        app.chat.todo = app.todo_feed.get(&session).cloned();
    }
    let Some(folder) = app.notification_folder.clone() else {
        return Task::none();
    };
    let mut notices = if app.settings.notify_todo_done {
        notices
    } else {
        Vec::new()
    };
    if app.settings.notify_todo_stuck {
        notices.extend(stuck);
    }
    if notices.is_empty() || !app.settings.notify_needs {
        return Task::none();
    }
    let sound = app.settings.notification_sound;
    crate::work::perform(
        async move { deliver(&folder, notices, sound) },
        Msg::Notified,
    )
}

/// The pull requests sessions opened since the last scan: each is watched like a link the terminal shows.
pub(super) fn link_opened(app: &mut App, before: &HashMap<SessionId, CachedLog>) -> Task<Msg> {
    let opened: Vec<(String, String)> = app
        .todo_cache
        .iter()
        .filter_map(|(session, log)| {
            let url = log.pull.clone()?;
            let known = before.get(session).and_then(|log| log.pull.as_ref());
            (known != Some(&url)).then(|| (session.0.to_string(), url))
        })
        .collect();
    let tasks = opened
        .into_iter()
        .map(|(key, url)| super::pr_links::link_session(app, key, &url));
    Task::batch(tasks.collect::<Vec<_>>())
}

/// Names the panes after what their sessions are about.
fn name_by_topic(app: &mut App) {
    let mut changed = false;
    for pane in &mut app.panes {
        let read = app.todo_cache.get(&pane.snapshot.session);
        if let Some(topic) = read.and_then(|log| log.topic.clone()) {
            if pane.topic.as_ref() != Some(&topic) {
                pane.topic = Some(topic);
                changed = true;
            }
        }
    }
    if changed {
        crate::pane::name_panes(&mut app.panes);
    }
}

/// A step in progress this long with a silent log looks stuck.
pub const STALL_AFTER: Duration = Duration::from_secs(10 * 60);

/// The steps that just came to look stuck; each is reported once, until another step runs.
fn stalled(app: &mut App, next: &std::collections::HashMap<SessionId, Progress>) -> Vec<Notice> {
    let first = !app.todo_feed_initialized;
    let mut notices = Vec::new();
    app.todo_stalled
        .retain(|session, _| next.contains_key(session));
    for (session, progress) in next {
        let Some(pane) = app.panes.iter().find(|p| p.snapshot.session == *session) else {
            continue;
        };
        let quiet = app
            .todo_cache
            .get(session)
            .and_then(|log| log.modified)
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|silent| silent >= STALL_AFTER);
        let working = pane.activity == Some(dawsha_status::rules::RuleState::Working);
        if !quiet || !working || all_done(progress) || progress.current.is_empty() {
            if app.todo_stalled.get(session) != Some(&progress.current) {
                app.todo_stalled.remove(session);
            }
            continue;
        }
        let before = app.todo_stalled.insert(*session, progress.current.clone());
        if !first && before.as_ref() != Some(&progress.current) {
            notices.push(Notice {
                session: session.0,
                title: format!("A step looks stuck: {}", progress.current),
                pane: pane.name.clone(),
                project: pane.launch.as_ref().map_or_else(String::new, |launch| {
                    let folder = launch.cwd.trim_end_matches(['\\', '/']);
                    folder.rsplit(['\\', '/']).next().unwrap_or("").to_string()
                }),
            });
        }
    }
    notices
}

/// The state of a session for its to-do list; None once its pane is gone.
pub fn state_of_session(app: &App, session: SessionId) -> Option<crate::frame::model::State> {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .map(super::sidebar::pane_state)
}

/// The short progress line used by the sidebar and Home.
pub fn progress_line(app: &App, session: SessionId) -> Option<String> {
    let progress = app.todo_feed.get(&session)?;
    Some(crate::todo_truth::line(
        progress,
        app.todo_plans.get(&session).map(Vec::as_slice),
        state_of_session(app, session),
    ))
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
