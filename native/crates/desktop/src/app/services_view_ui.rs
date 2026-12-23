//! The Services screen's own controls: the project choice, the Run commands panel, following a service's output,
//! "Send to agent" and the readings only this screen shows. Disk and process work runs off the window's thread.

use std::sync::Arc;
use std::time::{Duration, Instant};

use dawsha_services::dev_port_actions::{port_url, visible_ports};
use dawsha_services::dev_ports::DevPort;
use iced::Task;

mod agent;
mod feed;

use super::prefs::change_settings;
use super::services_ui::{notice, services_show, wrap};
use super::{App, Layout, Msg};
use crate::services_ui::{self as ui, LocalDraft, Msg as ServicesMsg, Page};
use crate::services_view::ViewMsg;

pub use agent::agent_sessions;
use agent::{into_new, into_session};
pub use feed::{attached, can_pause, container_name, followed_port};
use feed::{external, follow, follow_container};
pub(in crate::app) use feed::{logs_shown, project_output, rows};

const ROWS_EVERY: Duration = Duration::from_millis(250);
const HTTP_EVERY: Duration = Duration::from_millis(1500);
const USAGE_EVERY: Duration = Duration::from_secs(2);
/// The terminal rows read for a followed session.
const TERMINAL_ROWS: usize = 400;

/// The projects the picker offers, as folder and name.
pub fn project_list(app: &App) -> Vec<(String, String)> {
    super::sidebar::projects(app)
        .into_iter()
        .filter(|project| !project.folder.is_empty())
        .map(|project| (project.folder, project.name))
        .collect()
}

/// The folder the screen shows: the person's choice while it is still a project, else the current folder.
pub(super) fn shown_folder(app: &App) -> Option<String> {
    let projects = project_list(app);
    app.services
        .view
        .chosen
        .clone()
        .filter(|chosen| {
            projects
                .iter()
                .any(|(folder, _)| crate::recent::same(folder, chosen))
        })
        .or_else(|| app.settings.folder.clone())
}

/// The screen's timed work: the log rows, the followed live requests and the process readings.
pub(super) fn tick(app: &mut App, now: Instant) -> Vec<Task<Msg>> {
    let mut tasks = Vec::new();
    if logs_shown(app) && app.services.view.rows_next.is_none_or(|next| now >= next) {
        app.services.view.rows_next = Some(now + ROWS_EVERY);
        tasks.push(rows(app));
    }
    if logs_shown(app)
        && !app.services.view.paused
        && ui::due(
            app.services.live_requests_next,
            now,
            app.services.live_requests_busy,
        )
    {
        if let Some(task) = read_http(app, now) {
            tasks.push(task);
        }
    }
    if app.layout == Layout::Services && app.services.page == Page::Overview {
        if let Some(task) = read_usage(app, now) {
            tasks.push(task);
        }
    }
    if app.layout == Layout::Services && app.services.page == Page::Performance {
        if let Some(task) = follow_performance(app, now) {
            tasks.push(task);
        }
    }
    tasks
}

fn read_http(app: &mut App, now: Instant) -> Option<Task<Msg>> {
    let (pid, port, started_at) = external(app)?;
    if !crate::live_requests::helper_available() {
        return None;
    }
    let key = app.services.view.followed.clone()?;
    let closed = app
        .services
        .live_requests
        .as_ref()
        .is_some_and(|(_, data)| data.closed);
    if closed {
        return None;
    }
    let runtime = Arc::clone(&app.services.runtime);
    let ticket = match &app.services.live_requests {
        Some(_) => app.services.live_requests_ticket,
        None => runtime.begin_live_requests()?,
    };
    app.services.live_requests_ticket = ticket;
    app.services.live_requests_busy = true;
    app.services.live_requests_next = Some(now + HTTP_EVERY);
    Some(Task::perform(
        async move { runtime.live_requests(ticket, pid, port, started_at) },
        move |result| {
            wrap(ServicesMsg::View(ViewMsg::Http {
                ticket,
                key,
                result,
            }))
        },
    ))
}

/// Starts the live requests of the Performance item on screen when it can have them.
fn follow_performance(app: &mut App, now: Instant) -> Option<Task<Msg>> {
    if app.services.performance.is_paused()
        || app.services.live_requests.is_some()
        || !ui::due(
            app.services.live_requests_next,
            now,
            app.services.live_requests_busy,
        )
        || !crate::live_requests::helper_available()
    {
        return None;
    }
    let items = super::services_pages_ui::perf_list(&app.services);
    let chosen = app.services.perf_selected.as_deref();
    let item = items
        .iter()
        .find(|item| Some(item.key.as_str()) == chosen)
        .or_else(|| items.first())?
        .clone();
    if !item.http {
        return None;
    }
    app.services.perf_selected = Some(item.key.clone());
    app.services.live_requests_next = Some(now + HTTP_EVERY);
    Some(Task::done(wrap(ServicesMsg::LiveRequestsStart {
        key: item.key,
        pid: item.pid?,
        port: item.port?,
        started_at: item.started_at?,
    })))
}

fn read_usage(app: &mut App, now: Instant) -> Option<Task<Msg>> {
    if !ui::due(app.services.sample_next, now, app.services.sample_busy) {
        return None;
    }
    let pids: Vec<u32> = {
        let snapshot = app.services.ports.as_ref()?;
        visible_ports(&snapshot.ports, false)
            .iter()
            .map(|port| port.pid)
            .collect()
    };
    app.services.sample_next = Some(now + USAGE_EVERY);
    app.services.sample_busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    Some(Task::perform(
        async move {
            runtime
                .sample(&pids, &[])
                .processes
                .iter()
                .map(|process| (process.pid, process.memory_mb, process.cpu))
                .collect::<Vec<_>>()
        },
        |readings| wrap(ServicesMsg::View(ViewMsg::Usage(readings))),
    ))
}

/// Ends whatever is being followed: the container reader and the live requests.
pub(super) fn stop_following(app: &mut App) -> Task<Msg> {
    app.services.runtime.stop_container_log();
    if app.services.live_requests.is_none() && !app.services.live_requests_busy {
        return Task::none();
    }
    let runtime = Arc::clone(&app.services.runtime);
    let ticket = runtime.cancel_live_requests();
    app.services.live_requests = None;
    app.services.live_requests_busy = false;
    app.services.live_requests_next = None;
    let Some(ticket) = ticket else {
        return Task::none();
    };
    app.services.live_requests_ticket = ticket;
    Task::perform(
        async move { runtime.stop_live_requests(ticket) },
        |result| wrap(ServicesMsg::LiveRequestsStopped(result)),
    )
}

fn pick_project(app: &mut App, folder: String) -> Task<Msg> {
    let stop = project_output(app);
    app.services.view.chosen = Some(folder);
    app.services.view.run_filter.clear();
    app.services.view.editing = None;
    app.services.view.manager.clear();
    app.services.view.deps_open = false;
    Task::batch([stop, services_show(app)])
}

fn added(app: &mut App, folder: Option<String>) -> Task<Msg> {
    let Some(clean) = folder.as_deref().and_then(crate::recent::clean) else {
        return Task::none();
    };
    change_settings(app, |settings| {
        settings.recent_folders = crate::recent::push(
            &settings.recent_folders,
            &clean,
            crate::settings::RECENT_CAP,
        );
        settings.sidebar.add_folder(&clean);
    });
    if app.layout != Layout::Services {
        return Task::none();
    }
    let task = pick_project(app, clean);
    app.services.view.runs_open = true;
    task
}

fn open_form(app: &mut App, current: bool) {
    let command = current
        .then(|| app.services.selected_command().cloned())
        .flatten();
    let id = command.as_ref().map_or_else(
        || crate::services_pages::new_local_id(ui::now_millis(), 0),
        |command| command.id.clone(),
    );
    app.services.draft = command.map_or_else(
        || LocalDraft {
            cwd: ".".to_string(),
            ..LocalDraft::default()
        },
        |command| LocalDraft {
            name: command.name,
            cwd: command.cwd,
            shell: command.display,
        },
    );
    app.services.view.editing = Some(id);
}

pub(super) fn update(app: &mut App, message: ViewMsg) -> Task<Msg> {
    match message {
        ViewMsg::DismissNotice => app.services.notice = None,
        ViewMsg::PickProject(folder) => return pick_project(app, folder),
        ViewMsg::AddProject => {
            let dialog = rfd::AsyncFileDialog::new().set_title("Add project");
            return Task::perform(dialog.pick_folder(), |picked| {
                wrap(ServicesMsg::View(ViewMsg::ProjectPicked(
                    picked.map(|folder| folder.path().display().to_string()),
                )))
            });
        }
        ViewMsg::ProjectPicked(folder) => return added(app, folder),
        ViewMsg::ToggleRuns => {
            app.services.view.runs_open = !app.services.view.runs_open;
            app.services.view.editing = None;
        }
        ViewMsg::Manager(manager) => {
            app.services.view.manager = manager;
            return rediscover(app);
        }
        ViewMsg::RefreshRuns => return rediscover(app),
        ViewMsg::AddCommand => open_form(app, false),
        ViewMsg::EditCommand => open_form(app, true),
        ViewMsg::CancelEdit => {
            app.services.view.editing = None;
            app.services.draft = LocalDraft::default();
        }
        ViewMsg::ToggleDeps => app.services.view.deps_open = !app.services.view.deps_open,
        ViewMsg::Follow(key) => return follow(app, key),
        ViewMsg::FollowContainer(id) => return follow_container(app, id),
        ViewMsg::ProjectOutput => {
            app.services.view.run_filter.clear();
            app.services.log_query.clear();
            app.services.log_level.clear();
            let stop = project_output(app);
            if app.services.page == Page::Containers {
                app.services.page = Page::Logs;
            }
            return Task::batch([stop, rows(app)]);
        }
        ViewMsg::RunFilter(id) => {
            app.services.view.run_filter = id;
            let stop = project_output(app);
            return Task::batch([stop, rows(app)]);
        }
        ViewMsg::ClearFilters => {
            app.services.log_query.clear();
            app.services.log_level.clear();
            return rows(app);
        }
        ViewMsg::PauseFeed => {
            app.services.view.paused = !app.services.view.paused;
            return rows(app);
        }
        ViewMsg::LogScrolled(at_end) => app.services.view.scrolled_up = !at_end,
        ViewMsg::HoverRow(row) => app.services.view.hover = row,
        ViewMsg::AskAgent(line) => {
            app.services.view.agent_menu = Some(line);
            if let [only] = agent_sessions(app)[..] {
                return into_session(app, only);
            }
        }
        ViewMsg::CloseAgentMenu => app.services.view.agent_menu = None,
        ViewMsg::AskSession(index) => return into_session(app, index),
        ViewMsg::AskNew(index) => return into_new(app, index),
        ViewMsg::OpenSession(index) => {
            if index < app.panes.len() {
                app.focused = index;
                return Task::done(Msg::SetLayout(Layout::Focus));
            }
        }
        ViewMsg::Usage(readings) => {
            app.services.sample_busy = false;
            app.services.view.usage = readings
                .into_iter()
                .map(|(pid, memory, cpu)| (pid, (memory, cpu)))
                .collect();
        }
        ViewMsg::CopyAddress(url) => {
            notice(app, "Copied the address.", false);
            return iced::clipboard::write(url);
        }
        ViewMsg::ShowAllPorts(all) => {
            crate::app::prefs::change_settings(app, |settings| settings.show_all_ports = all);
        }
        ViewMsg::PerfFilter(filter) => app.services.view.filter = filter,
        ViewMsg::PerfStatus(filter) => app.services.view.status_filter = filter,
        ViewMsg::Http {
            ticket,
            key,
            result,
        } => {
            if app.services.live_requests_ticket == ticket
                && app.services.view.followed.as_deref() == Some(key.as_str())
            {
                app.services.live_requests_busy = false;
                if !result.output.is_empty() {
                    app.services.view.feed = result.output.clone();
                }
                app.services.live_requests = Some((key, result));
            }
        }
    }
    Task::none()
}

fn rediscover(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.services.folder.clone() else {
        return Task::none();
    };
    let manager = app.services.view.manager.clone();
    let Some(request_id) = app.services.config_request.checked_add(1) else {
        return Task::none();
    };
    app.services.config_request = request_id;
    app.services.discovering = true;
    let runtime = Arc::clone(&app.services.runtime);
    let target = folder.clone();
    Task::perform(
        async move {
            let manager = (!manager.is_empty()).then_some(manager.as_str());
            runtime
                .discover_as(&target, None, manager)
                .map(Some)
                .map_err(|error| error.message().to_string())
        },
        move |result| {
            wrap(ServicesMsg::ConfigChosen {
                request_id,
                folder,
                result,
            })
        },
    )
}

/// The address of a port, as Copy and Open use it.
pub fn address(port: &DevPort) -> String {
    port_url(port)
}
