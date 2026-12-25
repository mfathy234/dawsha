//! The What is slow page: reading what was waited for, looking at the processor while the page is open, and the
//! changes its buttons make after asking.

use super::{sidebar, App, Layout, Msg};
use crate::pane::Kind;
use crate::slow::checks::{self, Ran};
use crate::slow::cpu::{self, Look, Root, Use};
use crate::slow::hook_edit::{self, Undo};
use crate::slow::hooks::{Log, Logs};
use crate::slow::mcp::Seen;
use crate::slow::report::{self, Action, Period, Project, Waiting};
use chrono::Utc;
use dawsha_agents::scan::Agent;
use dawsha_core::ids::SessionId;
use dawsha_sessions::candidates::gather;
use dawsha_sessions::{ResumeQuery, SessionHomes};
use dawsha_turns::checks::{CheckResult, CheckStatus};
use dawsha_winsafe::TreeProcess;
use iced::Task;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Between two looks at the processor, and before the second one.
const LOOK_EVERY: Duration = Duration::from_secs(2);
const SECOND_LOOK: Duration = Duration::from_secs(1);
const READ_EVERY: Duration = Duration::from_secs(30);
const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Debug, Default)]
struct Cache {
    logs: Logs,
    servers: Seen,
}

/// What waits for a yes.
#[derive(Debug, Clone)]
pub enum Ask {
    /// A change to a project's settings, of the row with this key.
    Change(String, Action),
    /// Ending a program a session started.
    Stop {
        root: u32,
        process: TreeProcess,
        name: String,
        says: String,
    },
}

#[derive(Debug, Default)]
pub struct SlowState {
    pub period: Period,
    /// None until the first read ends.
    pub waiting: Option<Waiting>,
    pub uses: Vec<Use>,
    pub ask: Option<Ask>,
    /// The changed rows: what each shows now and what puts it back.
    pub done: HashMap<String, (&'static str, Vec<Undo>)>,
    pub error: Option<String>,
    /// Where check times and the copies of changed settings are kept; None keeps nothing.
    pub data: Option<PathBuf>,
    /// Claude's cache folder, which holds its MCP logs.
    pub claude_cache: Option<PathBuf>,
    cache: Arc<Mutex<Cache>>,
    request: u64,
    reading: bool,
    read_at: Option<Instant>,
    before: Option<Look>,
    looking: bool,
    looked_at: Option<Instant>,
}

impl SlowState {
    /// Whether the processor is being looked at.
    pub fn watching(&self) -> bool {
        self.looking || self.before.is_some()
    }
}

#[derive(Debug, Clone)]
pub enum SlowMsg {
    Period(Period),
    Read(u64, Waiting),
    Looked(Option<Look>),
    Ask(Ask),
    Yes,
    No,
    Changed(String, &'static str, Result<Vec<Undo>, String>),
    Undo(String),
    Undone(String, Result<(), String>),
    Stopped(Result<(), String>),
    Open(SessionId),
    Noted(Result<(), String>),
}

fn send(message: SlowMsg) -> Msg {
    Msg::Slow(message)
}

/// The page was opened.
pub(super) fn show(app: &mut App) -> Task<Msg> {
    app.slow.error = None;
    app.slow.ask = None;
    read(app, Instant::now())
}

/// The running sessions, each with the process its terminal started.
fn roots(app: &App) -> Vec<Root> {
    app.panes
        .iter()
        .filter(|pane| !pane.ended())
        .filter_map(|pane| {
            let launch = pane.launch.as_ref().filter(|launch| launch.pid != 0)?;
            Some(Root {
                session: pane.snapshot.session,
                pid: launch.pid,
                shell: pane.kind == Kind::Shell,
            })
        })
        .collect()
}

/// Looks at the processor and reads again while the page is open; does nothing at all while it is not.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app.layout != Layout::Slow || app.show_settings {
        if app.slow.before.is_some() {
            app.slow.before = None;
            app.slow.uses.clear();
        }
        return Task::none();
    }
    let reading = app
        .slow
        .read_at
        .is_none_or(|at| now.duration_since(at) >= READ_EVERY);
    let reread = if reading {
        read(app, now)
    } else {
        Task::none()
    };
    let wait = if app.slow.uses.is_empty() {
        SECOND_LOOK
    } else {
        LOOK_EVERY
    };
    let due = !app.slow.looking
        && app
            .slow
            .looked_at
            .is_none_or(|at| now.duration_since(at) >= wait);
    if !due {
        return reread;
    }
    app.slow.looking = true;
    app.slow.looked_at = Some(now);
    let roots = roots(app);
    let look = crate::work::perform(
        async move { cpu::look(&roots, std::process::id()) },
        |look| send(SlowMsg::Looked(look)),
    );
    Task::batch([reread, look])
}

fn projects(app: &App) -> Vec<Project> {
    sidebar::projects(app)
        .into_iter()
        .filter(|project| {
            !project.id.is_empty()
                && dawsha_core::local_path::is_local(std::path::Path::new(&project.folder))
        })
        .map(|project| Project {
            id: project.id,
            name: project.name,
            folder: project.folder,
        })
        .collect()
}

fn running_checks(app: &App) -> Vec<String> {
    app.turns
        .cards
        .values()
        .filter_map(|card| card.checks.as_ref())
        .flat_map(|checks| checks.results.iter())
        .filter(|result| result.status == CheckStatus::Running)
        .map(|result| crate::ask_mask::mask_secrets(&result.display))
        .collect()
}

fn read(app: &mut App, now: Instant) -> Task<Msg> {
    app.slow.read_at = Some(now);
    let period = app.slow.period;
    if period == Period::Now {
        app.slow.waiting = Some(report::now(running_checks(app)));
        app.slow.read_at = None;
        return Task::none();
    }
    if app.slow.reading {
        return Task::none();
    }
    let Some(homes) = app
        .locations
        .sessions
        .clone()
        .or_else(SessionHomes::from_env)
    else {
        return Task::none();
    };
    app.slow.reading = true;
    app.slow.request += 1;
    let request = app.slow.request;
    let projects = projects(app);
    let cache = Arc::clone(&app.slow.cache);
    let claude = app.slow.claude_cache.clone();
    let times = app.slow.data.as_deref().map(checks::file_in);
    let midnight = chrono::Local::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|at| at.and_local_timezone(chrono::Local).earliest())
        .map_or(0, |at| at.timestamp_millis());
    crate::work::perform(
        async move {
            let now = Utc::now().timestamp_millis();
            let since = match period {
                Period::Week => now - WEEK_MS,
                _ => midnight,
            };
            gather_report(
                period,
                since,
                now - WEEK_MS,
                &projects,
                &homes,
                &cache,
                claude,
                times,
            )
        },
        move |report| send(SlowMsg::Read(request, report)),
    )
}

#[allow(clippy::too_many_arguments)]
fn gather_report(
    period: Period,
    since: i64,
    week: i64,
    projects: &[Project],
    homes: &SessionHomes,
    cache: &Mutex<Cache>,
    claude: Option<PathBuf>,
    times: Option<PathBuf>,
) -> Waiting {
    let listed: Vec<dawsha_sessions::Project> = projects
        .iter()
        .map(|project| dawsha_sessions::Project {
            id: project.id.clone(),
            name: project.name.clone(),
            folder: project.folder.clone(),
        })
        .collect();
    let query = ResumeQuery {
        agent: Some(Agent::Claude),
        ..ResumeQuery::default()
    };
    let logs: Vec<Log> = gather(&listed, &query, homes, Some(week))
        .candidates
        .into_iter()
        .filter(|found| found.modified_at >= week)
        .map(|found| Log {
            path: found.path,
            project: found.project_id,
            size: found.size,
        })
        .collect();
    let folders: Vec<(String, String)> = projects
        .iter()
        .map(|project| (project.id.clone(), project.folder.clone()))
        .collect();
    let mut held = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    held.logs.read(&logs, week);
    let totals = held.logs.since(since);
    let starts = claude
        .map(|claude| held.servers.starts(&claude, &folders, since))
        .unwrap_or_default();
    let ran = times
        .map(|file| checks::since(&file, since))
        .unwrap_or_default();
    report::waiting(period, &totals, &ran, &starts, projects)
}

/// Notes how long each finished check of a run took, under its run configuration's name.
pub(super) fn note_checks(app: &App, session: SessionId, results: &[CheckResult]) -> Task<Msg> {
    let Some(data) = app.slow.data.clone() else {
        return Task::none();
    };
    let Some(folder) = super::turns::folder_of(app, session) else {
        return Task::none();
    };
    let saved = app.settings.run_commands.clone();
    let timed: Vec<(String, f64)> = results
        .iter()
        .filter(|result| matches!(result.status, CheckStatus::Passed | CheckStatus::Failed))
        .map(|result| (result.command_id.clone(), result.seconds))
        .collect();
    crate::work::perform(
        async move {
            let commands = super::turns::checks::commands_of(&folder, &saved).unwrap_or_default();
            let at = Utc::now().timestamp_millis();
            let ran: Vec<Ran> = timed
                .into_iter()
                .filter_map(|(id, seconds)| {
                    let command = commands.iter().find(|command| command.id == id)?;
                    Some(Ran {
                        at,
                        folder: folder.clone(),
                        name: crate::ask_mask::mask_secrets(&command.name),
                        ms: (seconds.max(0.0) * 1_000.0) as u64,
                    })
                })
                .collect();
            checks::note(&checks::file_in(&data), &ran)
                .map_err(|error| format!("The check's time was not kept: {error}"))
        },
        |result| send(SlowMsg::Noted(result)),
    )
}

pub(super) fn update(app: &mut App, message: SlowMsg) -> Task<Msg> {
    match message {
        SlowMsg::Period(period) => {
            app.slow.period = period;
            app.slow.waiting = None;
            app.slow.request += 1;
            app.slow.reading = false;
            return read(app, Instant::now());
        }
        SlowMsg::Read(request, report) => {
            if request == app.slow.request {
                app.slow.reading = false;
                app.slow.waiting = Some(report);
            }
        }
        SlowMsg::Looked(look) => {
            app.slow.looking = false;
            if app.layout != Layout::Slow {
                return Task::none();
            }
            let Some(look) = look else {
                return Task::none();
            };
            if let Some(before) = &app.slow.before {
                let processors = std::thread::available_parallelism().map_or(1, |n| n.get());
                app.slow.uses =
                    cpu::uses(before, &look, &roots(app), std::process::id(), processors);
            }
            app.slow.before = Some(look);
        }
        SlowMsg::Ask(ask) => {
            app.slow.error = None;
            app.slow.ask = Some(ask);
        }
        SlowMsg::No => app.slow.ask = None,
        SlowMsg::Yes => return confirmed(app),
        SlowMsg::Changed(key, done, result) => match result {
            Ok(undo) => {
                app.slow.done.insert(key, (done, undo));
            }
            Err(error) => app.slow.error = Some(error),
        },
        SlowMsg::Undo(key) => {
            let Some((_, changes)) = app.slow.done.get(&key).cloned() else {
                return Task::none();
            };
            return crate::work::perform(async move { hook_edit::undo(&changes) }, move |result| {
                send(SlowMsg::Undone(key.clone(), result))
            });
        }
        SlowMsg::Undone(key, result) => match result {
            Ok(()) => {
                app.slow.done.remove(&key);
                return read(app, Instant::now());
            }
            Err(error) => app.slow.error = Some(error),
        },
        SlowMsg::Stopped(result) => {
            app.slow.error = result.err();
            app.slow.before = None;
            app.slow.uses.clear();
        }
        SlowMsg::Open(session) => {
            let Some(at) = super::position(app, session) else {
                return Task::none();
            };
            let shown = super::update(app, Msg::SetLayout(Layout::Focus));
            let focused = super::update(app, Msg::Focus(at));
            return Task::batch([shown, focused]);
        }
        SlowMsg::Noted(result) => {
            if let Err(error) = result {
                app.status = error;
            }
        }
    }
    Task::none()
}

fn confirmed(app: &mut App) -> Task<Msg> {
    match app.slow.ask.take() {
        Some(Ask::Change(key, action)) => {
            let Some(data) = app.slow.data.clone() else {
                return Task::none();
            };
            let done = action.done;
            crate::work::perform(
                async move {
                    hook_edit::apply(&action.folder, &action.change, &data.join("slow-backups"))
                },
                move |result| send(SlowMsg::Changed(key.clone(), done, result)),
            )
        }
        Some(Ask::Stop { root, process, .. }) => {
            crate::work::perform(async move { cpu::stop(root, process) }, |result| {
                send(SlowMsg::Stopped(result))
            })
        }
        None => Task::none(),
    }
}
