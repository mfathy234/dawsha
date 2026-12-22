//! What the log pane follows: the project's runs, one service or one container.

use dawsha_services::dev_ports::DevPort;
use dawsha_services::service_logs::ServiceOutput;
use iced::widget::operation;
use iced::widget::scrollable::RelativeOffset;
use iced::Task;

use super::{pick_project, project_list, stop_following, TERMINAL_ROWS};
use crate::app::{App, Layout, Msg};
use crate::services_ui::Page;
use crate::services_view::{port_key, run_outputs, Source, LOG_SCROLL};

/// Whether the log pane is on screen.
pub(in crate::app) fn logs_shown(app: &App) -> bool {
    app.layout == Layout::Services
        && matches!(
            app.services.page,
            Page::Overview | Page::Logs | Page::Containers
        )
}

/// The followed port as it was last read.
pub fn followed_port(app: &App) -> Option<&DevPort> {
    let key = app.services.view.followed.as_deref()?;
    app.services
        .ports
        .as_ref()?
        .ports
        .iter()
        .find(|port| port_key(port) == key)
}

/// Whether the followed port's output is read from the process itself: no run, no session, no file.
pub(super) fn external(app: &App) -> Option<(u32, u16, i64)> {
    let port = followed_port(app)?;
    let attached = attached(app, port);
    if port.run.is_some() || port.tab_id.is_some() || attached {
        return None;
    }
    Some((port.pid, port.port, port.started_at?))
}

/// Whether the person attached a log file to this port's process.
pub fn attached(app: &App, port: &DevPort) -> bool {
    app.services
        .service_log
        .as_ref()
        .is_some_and(|log| log.pid == port.pid && log.port == port.port)
}

/// Whether the Pause button applies to what is followed.
pub fn can_pause(app: &App) -> bool {
    app.services.container_id.is_some()
        || followed_port(app)
            .is_some_and(|port| attached(app, port) || port.tab_id.is_some() && port.run.is_none())
}

/// The name of the followed container.
pub fn container_name(app: &App) -> Option<&str> {
    let id = app.services.container_id.as_deref()?;
    app.services
        .containers
        .iter()
        .find(|container| container.id == id)
        .map(|container| container.name.as_str())
}

/// The words and the outputs the log pane shows now.
fn read_source(app: &mut App) -> (String, Vec<ServiceOutput>) {
    let folder = app
        .services
        .discovered
        .as_ref()
        .map_or_else(String::new, |found| found.folder.clone());
    if app.services.container_id.is_some() {
        crate::app::services_pages_ui::container_log_tick(app);
        let name = container_name(app).unwrap_or("Container").to_string();
        return match &app.services.container_log {
            Some(Err(error)) => (error.clone(), Vec::new()),
            Some(Ok(text)) if !text.trim().is_empty() => (
                String::new(),
                vec![ServiceOutput {
                    name,
                    output: text.clone(),
                }],
            ),
            _ => (
                "No output from this container yet. Listening for new lines…".to_string(),
                Vec::new(),
            ),
        };
    }
    if app.services.page == Page::Containers {
        return (
            "Select a container above to follow its Docker logs.".to_string(),
            Vec::new(),
        );
    }
    let Some(port) = followed_port(app).cloned() else {
        let only = app.services.view.run_filter.as_str();
        return (
            String::new(),
            run_outputs(&app.services.runs, &folder, only),
        );
    };
    let one = |name: &str, output: String| {
        vec![ServiceOutput {
            name: name.to_string(),
            output,
        }]
    };
    if attached(app, &port) {
        return match app.services.service_log.as_ref() {
            Some(log) => (
                log.error.clone().unwrap_or_default(),
                one(&log.name, log.output.clone()),
            ),
            None => (String::new(), Vec::new()),
        };
    }
    if let Some(run) = &port.run {
        return (
            String::new(),
            run_outputs(&app.services.runs, &folder, &run.id),
        );
    }
    if let Some(tab) = &port.tab_id {
        let session = app
            .panes
            .iter()
            .map(|pane| pane.snapshot.session)
            .find(|session| session.0.to_string() == *tab);
        let text = session.map_or_else(String::new, |session| {
            crate::app::agent_panes::screen_of(app, session, TERMINAL_ROWS)
        });
        return (String::new(), one(&port.name, text));
    }
    http_source(app, &port)
}

fn http_source(app: &App, port: &DevPort) -> (String, Vec<ServiceOutput>) {
    let feed = app.services.view.feed.clone();
    let data = app
        .services
        .live_requests
        .as_ref()
        .map(|(_, snapshot)| snapshot);
    let message = if !crate::live_requests::helper_available() {
        "Live HTTP diagnostics unavailable. Attach a log file, or open Containers for Docker output."
    } else {
        match data {
            None => "Checking for live HTTP requests…",
            Some(data) if data.closed && !feed.is_empty() => {
                "HTTP feed disconnected. Refresh to reconnect."
            }
            Some(data) if data.closed => {
                "Live HTTP diagnostics unavailable. Refresh to retry, attach a log file, or open Containers for Docker output."
            }
            Some(data) if data.active => {
                "Listening for new HTTP requests. Send a request to this port."
            }
            Some(_) => "Starting live HTTP diagnostics…",
        }
    };
    let message = if feed.is_empty() {
        message.to_string()
    } else {
        String::new()
    };
    (
        message,
        vec![ServiceOutput {
            name: port.name.clone(),
            output: feed,
        }],
    )
}

/// Brings the log rows up to date, and keeps the list at its end when the reader is there.
pub(in crate::app) fn rows(app: &mut App) -> Task<Msg> {
    let (message, outputs) = if app.services.view.paused {
        (String::new(), held_outputs(app))
    } else {
        read_source(app)
    };
    let source = Source {
        outputs,
        query: &app.services.log_query,
        level: &app.services.log_level,
    };
    let stamp = source.stamp();
    let filtered = !source.query.is_empty() || !source.level.is_empty();
    let following = app.services.view.followed.is_some() || app.services.container_id.is_some();
    let changed = stamp != app.services.view.stamp;
    let found = changed.then(|| source.rows());
    if let Some(found) = found {
        app.services.view.stamp = stamp;
        if !app.services.view.paused {
            app.services.view.held = source.outputs;
        }
        app.services.view.rows = found;
    }
    let view = &mut app.services.view;
    view.empty = if !view.rows.is_empty() {
        String::new()
    } else if !message.is_empty() {
        message
    } else if filtered {
        "No output matches these filters.".to_string()
    } else if following {
        "Waiting for log output…".to_string()
    } else {
        "Select a service or start a project command to see its output here.".to_string()
    };
    if changed && !view.scrolled_up {
        return operation::snap_to(
            iced::widget::Id::new(LOG_SCROLL),
            RelativeOffset { x: 0.0, y: 1.0 },
        );
    }
    Task::none()
}

fn held_outputs(app: &App) -> Vec<ServiceOutput> {
    app.services.view.held.clone()
}

fn restart_feed(app: &mut App) {
    let view = &mut app.services.view;
    view.paused = false;
    view.feed.clear();
    view.held.clear();
    view.rows.clear();
    view.stamp = 0;
    view.scrolled_up = false;
    view.hover = None;
    view.agent_menu = None;
    app.services.live_requests_next = None;
}

/// Back to the project's own output.
pub(in crate::app) fn project_output(app: &mut App) -> Task<Msg> {
    let stop = stop_following(app);
    app.services.view.followed = None;
    app.services.container_id = None;
    app.services.container_log = None;
    restart_feed(app);
    stop
}

pub(super) fn follow(app: &mut App, key: String) -> Task<Msg> {
    let run = app
        .services
        .ports
        .as_ref()
        .and_then(|snapshot| snapshot.ports.iter().find(|port| port_key(port) == key))
        .and_then(|port| port.run.clone());
    let stop = project_output(app);
    let mut tasks = vec![stop];
    if let Some(run) = &run {
        let other = project_list(app).into_iter().find(|(folder, _)| {
            crate::recent::same(folder, &run.project_id)
                && app
                    .services
                    .folder
                    .as_deref()
                    .is_none_or(|shown| !crate::recent::same(shown, folder))
        });
        if let Some((folder, _)) = other {
            tasks.push(pick_project(app, folder));
        }
    }
    app.services.view.followed = Some(key);
    app.services.view.run_filter = run.map_or_else(String::new, |run| run.id);
    app.services.log_query.clear();
    app.services.log_level.clear();
    tasks.push(rows(app));
    Task::batch(tasks)
}

pub(super) fn follow_container(app: &mut App, id: String) -> Task<Msg> {
    if app.services.container_id.as_deref() == Some(id.as_str()) {
        return Task::none();
    }
    let stop = project_output(app);
    app.services.log_query.clear();
    app.services.log_level.clear();
    let view = crate::app::services_pages_ui::view_container(app, id);
    Task::batch([stop, view, rows(app)])
}
