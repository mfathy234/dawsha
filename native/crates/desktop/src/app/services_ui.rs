//! The Services layout's messages: the folder read when the layout opens, the dev ports (also on Home), the selected service or
//! the Performance items sampled on a throttle, and the starts, stops, restarts, port frees and package checks and updates. Each
//! one runs off the window's thread.

use std::sync::Arc;
use std::time::Instant;

use dawsha_services::deps_service::CheckedPackages;
use dawsha_services::dev_port_scan::PortsSnapshot;
use dawsha_services::run_commands::RunCommand;
use dawsha_services::service_history::Reading;
use iced::Task;

use super::services_pages_ui as pages;
use super::{App, Layout, Msg};
use crate::services_pages::{keep_picks, pane_roots, picked_packages, toggle_pick};
use crate::services_ui::{self as ui, Ask, Msg as ServicesMsg, Page};
use crate::services_ui_runtime::{Discovered, Runtime};

/// The sentence shown when the Services layout has no folder to read.
const NO_FOLDER: &str = "Choose a folder to see its services.";
/// The text shown when the packages were updated.
const UPDATED: &str = "Packages updated. Press Check to see what is left.";

/// Wraps a services message so it can be returned as a window message.
pub(super) fn wrap(message: ServicesMsg) -> Msg {
    Msg::Services(message)
}

/// Opens the Services layout: the folder is read at once, and the ports and the selected service on the next ticks.
pub(super) fn services_show(app: &mut App) -> Task<Msg> {
    app.services
        .runtime
        .load_overrides(app.settings.run_commands.clone());
    let Some(folder) = app.settings.folder.clone() else {
        app.services.reset_for(None);
        app.services.error = Some(NO_FOLDER.to_string());
        return Task::none();
    };
    if app.services.folder.as_deref() != Some(folder.as_str()) {
        app.services.reset_for(Some(folder.clone()));
    }
    app.services.ports_next = None;
    app.services.sample_next = None;
    if app.services.discovered.is_some() || app.services.discovering {
        return Task::none();
    }
    discover(app, folder)
}

/// Starts reading a folder's commands and packages off the window's thread.
fn discover(app: &mut App, folder: String) -> Task<Msg> {
    app.services.discovering = true;
    let runtime = Arc::clone(&app.services.runtime);
    Task::perform(
        async move {
            runtime
                .discover(&folder)
                .map_err(|error| error.message().to_string())
        },
        |result| wrap(ServicesMsg::Discovered(result)),
    )
}

/// The terminal panes' shell processes, for the port scanner to attribute ports to.
fn pane_pids(app: &App) -> Vec<(u64, u32)> {
    app.panes
        .iter()
        .filter_map(|pane| {
            pane.launch
                .as_ref()
                .map(|launch| (pane.snapshot.session.0, launch.pid))
        })
        .collect()
}

/// Reads the dev ports and samples the selected service again when their throttles have passed. Home reads the ports too.
pub(super) fn services_tick(app: &mut App, now: Instant) -> Task<Msg> {
    pages::container_log_tick(app);
    let on_services = app.layout == Layout::Services;
    if !on_services && app.layout != Layout::Home {
        return Task::none();
    }
    app.services.runtime.set_panes(pane_roots(pane_pids(app)));
    if on_services {
        app.services.runs = app.services.runtime.runs();
    }
    let mut tasks = Vec::new();
    if ui::due(app.services.ports_next, now, app.services.ports_busy) {
        app.services.ports_busy = true;
        app.services.ports_next = Some(now + ui::PORTS_EVERY);
        tasks.push(read_ports(app, false));
    }
    if on_services {
        let sampling_enabled =
            app.services.page != Page::Performance || app.services.performance.sampling_enabled();
        if sampling_enabled && ui::due(app.services.sample_next, now, app.services.sample_busy) {
            app.services.sample_next = Some(now + ui::SAMPLE_EVERY);
            tasks.extend(sample(app));
        }
        tasks.push(pages::containers_tick(app, now));
    }
    Task::batch(tasks)
}

fn read_ports(app: &App, force: bool) -> Task<Msg> {
    let runtime = Arc::clone(&app.services.runtime);
    Task::perform(async move { runtime.ports(force) }, |result| {
        wrap(ServicesMsg::Ports(result))
    })
}

/// Samples the Performance items on that page, or else the process of the selected run when it has one that is alive.
fn sample(app: &mut App) -> Option<Task<Msg>> {
    if app.services.page == Page::Performance {
        if !app.services.performance.sampling_enabled() {
            return None;
        }
        return pages::sample_performance(app);
    }
    let run = app.services.selected_run()?.clone();
    let pid = app
        .services
        .runtime
        .run_pids()
        .iter()
        .find(|root| root.id == run.id)
        .map(|root| root.pid)?;
    app.services.sample_busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    let at = ui::now_millis();
    Some(Task::perform(
        async move {
            let live = runtime.sample(&[pid], &[]);
            ui::readings_for(&live, &run.id, pid)
        },
        move |readings| wrap(ServicesMsg::Sampled { at, readings }),
    ))
}

/// Handles one Services message.
pub(super) fn services_update(app: &mut App, message: ServicesMsg) -> Task<Msg> {
    match message {
        ServicesMsg::Discovered(result) => discovered(app, result),
        ServicesMsg::Ports(result) => ports_read(app, result),
        ServicesMsg::Sampled { at, readings } => sampled(app, at, &readings),
        ServicesMsg::Done(result) => done(app, result),
        ServicesMsg::Checked(result) => checked(app, result),
        ServicesMsg::Select(id) => select(app, id),
        ServicesMsg::Start(id) => command_action(app, id, Action::Start),
        ServicesMsg::Restart(id) => command_action(app, id, Action::Restart),
        ServicesMsg::Stop(id) => stop_run(app, id),
        ServicesMsg::FreePort(port) => {
            let owner = port.run.as_ref().map(|run| run.name.clone());
            match ui::port_stop_ask(&port, owner.as_deref()) {
                Some(ask) => app.services.ask = Some(ask),
                None => notice(app, "Dawsha does not stop this process.", true),
            }
            Task::none()
        }
        ServicesMsg::CheckPackages => check_packages(app),
        ServicesMsg::AskUpdate => ask_update(app),
        ServicesMsg::Confirm => confirm(app),
        ServicesMsg::Cancel => {
            app.services.ask = None;
            Task::none()
        }
        ServicesMsg::LogQuery(text) => {
            app.services.log_query = text;
            Task::none()
        }
        ServicesMsg::LogLevel(level) => {
            app.services.log_level = level;
            Task::none()
        }
        ServicesMsg::Refresh => refresh(app),
        ServicesMsg::Page(page) => pages::page(app, page),
        ServicesMsg::Containers(result) => pages::containers(app, result),
        ServicesMsg::ViewContainer(id) => pages::view_container(app, id),
        ServicesMsg::ContainerLog { id, result } => pages::container_log(app, &id, result),
        ServicesMsg::EnvPage(page) => {
            app.services.env_page = page;
            Task::none()
        }
        ServicesMsg::TogglePackage(name) => {
            app.services.picked = toggle_pick(&app.services.picked, &name);
            Task::none()
        }
        ServicesMsg::PerfSelect(key) => {
            app.services.perf_selected = Some(key);
            Task::none()
        }
        ServicesMsg::PerformanceRange(range) => {
            app.services.performance.set_range(range);
            Task::none()
        }
        ServicesMsg::TogglePerformancePause => {
            app.services.performance.toggle_pause();
            app.services.sample_next = None;
            Task::none()
        }
        ServicesMsg::DraftName(text) => {
            app.services.draft.name = text;
            Task::none()
        }
        ServicesMsg::DraftCwd(text) => {
            app.services.draft.cwd = text;
            Task::none()
        }
        ServicesMsg::DraftShell(text) => {
            app.services.draft.shell = text;
            Task::none()
        }
        ServicesMsg::SaveLocal => pages::save_local(app),
        ServicesMsg::LocalSaved(result) => pages::local_saved(app, result),
        ServicesMsg::AskRemoveLocal(id) => {
            pages::ask_remove_local(app, &id);
            Task::none()
        }
    }
}

pub(super) fn refresh(app: &mut App) -> Task<Msg> {
    app.services.ports_next = None;
    app.services.sample_next = None;
    app.services.containers_next = None;
    match app.services.folder.clone() {
        Some(folder) if !app.services.discovering => discover(app, folder),
        _ => Task::none(),
    }
}

fn discovered(app: &mut App, result: Result<Discovered, String>) -> Task<Msg> {
    app.services.discovering = false;
    match result {
        Ok(found) => {
            let kept = app
                .services
                .selected
                .clone()
                .filter(|id| found.commands.iter().any(|c| &c.id == id));
            app.services.selected = kept.or_else(|| found.commands.first().map(|c| c.id.clone()));
            app.services.deps_error = None;
            app.services.error = None;
            app.services.discovered = Some(found);
        }
        Err(error) => {
            app.services.discovered = None;
            app.services.error = Some(error);
        }
    }
    Task::none()
}

fn ports_read(app: &mut App, result: Result<PortsSnapshot, String>) -> Task<Msg> {
    app.services.ports_busy = false;
    match result {
        Ok(snapshot) => {
            app.services.ports = Some(snapshot);
            app.services.ports_error = None;
        }
        Err(error) => app.services.ports_error = Some(error),
    }
    Task::none()
}

fn sampled(app: &mut App, at: i64, readings: &[Reading]) -> Task<Msg> {
    app.services.sample_busy = false;
    if app.services.page == Page::Performance && !app.services.performance.sampling_enabled() {
        return Task::none();
    }
    let tracked: Vec<String> = if app.services.page == Page::Performance {
        pages::perf_list(&app.services)
            .into_iter()
            .map(|item| item.key)
            .collect()
    } else {
        app.services
            .selected_run()
            .map(|run| run.id.clone())
            .into_iter()
            .collect()
    };
    if app.services.history.record(at, readings, &tracked).is_err() {
        app.services.history.clear();
    }
    Task::none()
}

fn done(app: &mut App, result: Result<String, String>) -> Task<Msg> {
    app.services.busy = false;
    app.services.ports_next = None;
    match result {
        Ok(text) => notice(app, &text, false),
        Err(error) => notice(app, &error, true),
    }
    Task::none()
}

fn checked(app: &mut App, result: Result<CheckedPackages, String>) -> Task<Msg> {
    app.services.deps_busy = false;
    match result {
        Ok(packages) => {
            app.services.picked = keep_picks(&app.services.picked, &packages.packages);
            app.services.deps = Some(packages);
            app.services.deps_error = None;
        }
        Err(error) => app.services.deps_error = Some(error),
    }
    Task::none()
}

fn select(app: &mut App, id: String) -> Task<Msg> {
    app.services.selected = Some(id);
    app.services.sample_next = None;
    Task::none()
}

/// Which command action a button asked for.
#[derive(Clone, Copy)]
enum Action {
    Start,
    Restart,
}

fn command_action(app: &mut App, id: String, action: Action) -> Task<Msg> {
    let Some(found) = app.services.discovered.as_ref() else {
        return Task::none();
    };
    let Some(command) = found.commands.iter().find(|c| c.id == id).cloned() else {
        return Task::none();
    };
    let folder = found.folder.clone();
    let selection = found.selection_id.clone();
    app.services.busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    Task::perform(
        async move { run_command(&runtime, &folder, &selection, &command, action) },
        |result| wrap(ServicesMsg::Done(result)),
    )
}

fn run_command(
    runtime: &Runtime,
    folder: &str,
    selection: &str,
    command: &RunCommand,
    action: Action,
) -> Result<String, String> {
    match action {
        Action::Start => runtime
            .start(folder, selection, command)
            .map(|run| format!("Started {}.", run.name))
            .map_err(|error| error.message().to_string()),
        Action::Restart => runtime
            .restart(folder, selection, command)
            .map(|run| format!("Restarted {}.", run.name))
            .map_err(|error| error.message().to_string()),
    }
}

/// Stops a run now: a stop is not asked for, as in the Electron window.
fn stop_run(app: &mut App, id: String) -> Task<Msg> {
    let name = app
        .services
        .runs
        .iter()
        .find(|run| run.id == id)
        .map(|run| run.name.clone())
        .unwrap_or_default();
    app.services.busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    Task::perform(
        async move {
            runtime
                .stop(&id)
                .map(|()| format!("Stopping {name}."))
                .map_err(|error| error.message().to_string())
        },
        |result| wrap(ServicesMsg::Done(result)),
    )
}

fn check_packages(app: &mut App) -> Task<Msg> {
    let Some((folder, project_id)) = app.services.discovered.as_ref().and_then(|found| {
        found
            .projects
            .first()
            .map(|project| (found.folder.clone(), project.id.clone()))
    }) else {
        return Task::none();
    };
    if app.services.deps_busy {
        return Task::none();
    }
    app.services.deps_busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    Task::perform(
        async move { runtime.check(&folder, &project_id) },
        |result| wrap(ServicesMsg::Checked(result)),
    )
}

fn ask_update(app: &mut App) -> Task<Msg> {
    let project = app
        .services
        .discovered
        .as_ref()
        .and_then(|found| found.projects.first().cloned());
    let all = app
        .services
        .deps
        .as_ref()
        .map(|c| c.packages.clone())
        .unwrap_or_default();
    let chosen = picked_packages(&all, &app.services.picked);
    if chosen.is_empty() {
        notice(app, "Pick at least one package to update.", true);
        return Task::none();
    }
    match project.and_then(|project| ui::update_ask(&project, &chosen)) {
        Some(ask) => app.services.ask = Some(ask),
        None => notice(app, "Nothing to update.", false),
    }
    Task::none()
}

/// Runs the action the person confirmed; the confirmation is taken away before anything runs.
fn confirm(app: &mut App) -> Task<Msg> {
    let Some(ask) = app.services.ask.take() else {
        return Task::none();
    };
    if let Ask::RemoveLocal { id, .. } = &ask {
        return pages::remove_local(app, id);
    }
    let Some(folder) = app
        .services
        .discovered
        .as_ref()
        .map(|found| found.folder.clone())
    else {
        return Task::none();
    };
    app.services.busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    let work = async move {
        match ask {
            Ask::StopPort {
                target, name, port, ..
            } => runtime
                .free_port(target)
                .map(|()| format!("Stopped {name} on :{port}.")),
            Ask::UpdatePackages {
                project_id,
                packages,
                ..
            } => runtime
                .update(&folder, &project_id, &packages)
                .map(|_| UPDATED.to_string()),
            Ask::RemoveLocal { .. } => Err("Nothing was removed.".to_string()),
        }
    };
    Task::perform(work, |result| wrap(ServicesMsg::Done(result)))
}

/// Shows a sentence under the layout; `failed` colours it as an error.
pub(super) fn notice(app: &mut App, text: &str, failed: bool) {
    app.services.notice = Some((text.to_string(), failed));
}
