//! The Services layout's messages: the folder read when the layout opens, the dev ports (also on Home), the selected service or
//! the Performance items sampled on a throttle, and the starts, stops, restarts, port frees and package checks and updates. Each
//! one runs off the window's thread.

use std::sync::Arc;

use dawsha_services::deps_service::CheckedPackages;
use dawsha_services::dev_port_scan::PortsSnapshot;
use dawsha_services::service_history::Reading;
use iced::Task;

use super::services_pages_ui as pages;
use super::services_view_ui as view_ui;
use super::{App, Layout, Msg};
use crate::services_pages::{keep_picks, toggle_pick};
use crate::services_ui::{self as ui, Ask, Msg as ServicesMsg, Page};
use crate::services_ui_runtime::Discovered;
mod actions;
mod polling;
use self::actions::{ask_update, check_packages, command_action, confirm, stop_run, Action};
pub(super) use self::polling::services_tick;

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
    let Some(folder) = view_ui::shown_folder(app) else {
        app.services.reset_for(None);
        app.services.error = Some(NO_FOLDER.to_string());
        return Task::none();
    };
    app.services.view.chosen = Some(folder.clone());
    if app.services.folder.as_deref() != Some(folder.as_str()) {
        app.services.reset_for(Some(folder.clone()));
    }
    app.services.ports_next = None;
    app.services.sample_next = None;
    app.services.view.stamp = 0;
    if view_ui::logs_shown(app) {
        if let Some(id) = &app.services.container_id {
            app.services.runtime.start_container_log(id);
        }
    }
    if app.services.discovered.is_some() || app.services.discovering {
        return Task::none();
    }
    discover(app, folder)
}

/// Starts reading a folder's commands and packages off the window's thread.
fn discover(app: &mut App, folder: String) -> Task<Msg> {
    app.services.discovering = true;
    let runtime = Arc::clone(&app.services.runtime);
    crate::work::perform(
        async move {
            runtime
                .discover(&folder)
                .map_err(|error| error.message().to_string())
        },
        |result| wrap(ServicesMsg::Discovered(result)),
    )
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
        ServicesMsg::ChooseConfig => {
            let Some(folder) = app.services.folder.clone() else {
                notice(app, NO_FOLDER, true);
                return Task::none();
            };
            let Some(request_id) = app.services.config_request.checked_add(1) else {
                notice(app, "Run configuration requests have run out of ids.", true);
                return Task::none();
            };
            app.services.config_request = request_id;
            app.services.discovering = true;
            let runtime = Arc::clone(&app.services.runtime);
            let pick_folder = folder.clone();
            crate::work::perform(
                async move {
                    let Some(file) = rfd::AsyncFileDialog::new()
                        .set_title("Choose solution/project or package.json")
                        .set_directory(&pick_folder)
                        .add_filter("Run configuration", &["sln", "slnx", "csproj", "json"])
                        .pick_file()
                        .await
                    else {
                        return Ok(None);
                    };
                    runtime
                        .discover_with_config(&pick_folder, Some(&file.path().to_string_lossy()))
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
        ServicesMsg::ConfigChosen {
            request_id,
            folder,
            result,
        } => {
            if app.services.config_request != request_id
                || app.services.folder.as_deref() != Some(folder.as_str())
            {
                return Task::none();
            }
            app.services.discovering = false;
            match result {
                Ok(Some(discovered)) => {
                    app.services.discovered = Some(discovered);
                    app.services.selected = None;
                    app.services.error = None;
                    app.services.notice = Some(("Run configuration loaded.".to_string(), false));
                }
                Ok(None) => {}
                Err(error) => notice(app, &error, true),
            }
            Task::none()
        }
        ServicesMsg::ChooseServiceLog { pid, port } => {
            let request_id = app.services.next_service_log_request;
            let Some(next_request_id) = request_id.checked_add(1) else {
                notice(app, "Service log requests have run out of ids.", true);
                return Task::none();
            };
            app.services.next_service_log_request = next_request_id;
            app.services.service_log_request = Some((request_id, pid, port));
            let runtime = Arc::clone(&app.services.runtime);
            let owner = std::process::id();
            crate::work::perform(
                async move {
                    let Some(file) = rfd::AsyncFileDialog::new()
                        .set_title("Choose a service log file")
                        .pick_file()
                        .await
                    else {
                        return Ok(None);
                    };
                    runtime
                        .select_service_log(owner, &file.path().to_string_lossy())
                        .map(Some)
                },
                move |result| {
                    wrap(ServicesMsg::ServiceLogSelected {
                        request_id,
                        owner,
                        pid,
                        port,
                        result,
                    })
                },
            )
        }
        ServicesMsg::ServiceLogSelected {
            request_id,
            owner,
            pid,
            port,
            result,
        } => {
            if app.services.service_log_request != Some((request_id, pid, port)) {
                if let Ok(Some(selected)) = result {
                    app.services
                        .runtime
                        .release_service_log(owner, &selected.id);
                }
                return Task::none();
            }
            app.services.service_log_request = None;
            match result {
                Ok(Some(selected)) => {
                    if let Some(previous) = app.services.service_log.take() {
                        app.services
                            .runtime
                            .release_service_log(previous.owner, &previous.id);
                    }
                    app.services.service_log = Some(crate::services_ui::ServiceLogView {
                        owner,
                        pid,
                        port,
                        id: selected.id,
                        name: selected.name,
                        offset: None,
                        output: String::new(),
                        error: None,
                    });
                    app.services.service_log_next = None;
                }
                Ok(None) => {}
                Err(error) => notice(app, &error, true),
            }
            Task::none()
        }
        ServicesMsg::ServiceLogRead { id, result } => {
            app.services.service_log_busy = false;
            let Some(log) = app.services.service_log.as_mut().filter(|log| log.id == id) else {
                return Task::none();
            };
            match result {
                Ok(chunk) => {
                    let mut lines = if chunk.reset {
                        Vec::new()
                    } else {
                        log.output.lines().map(str::to_string).collect()
                    };
                    lines.extend(
                        chunk
                            .output
                            .lines()
                            .filter(|line| !line.is_empty())
                            .map(str::to_string),
                    );
                    if lines.len() > 400 {
                        lines.drain(..lines.len() - 400);
                    }
                    log.output = lines.join("\n");
                    log.offset = Some(chunk.offset);
                    log.error = None;
                }
                Err(error) => log.error = Some(error),
            }
            app.services.service_log_next =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(1500));
            Task::none()
        }
        ServicesMsg::ReleaseServiceLog => {
            app.services.service_log_request = None;
            if let Some(log) = app.services.service_log.take() {
                app.services.runtime.release_service_log(log.owner, &log.id);
            }
            app.services.service_log_next = None;
            app.services.service_log_busy = false;
            Task::none()
        }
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
            view_ui::rows(app)
        }
        ServicesMsg::LogLevel(level) => {
            app.services.log_level = level;
            view_ui::rows(app)
        }
        ServicesMsg::View(message) => view_ui::update(app, message),
        ServicesMsg::Refresh => refresh(app),
        ServicesMsg::Page(page) => pages::page(app, page),
        ServicesMsg::ToggleMore => {
            app.services.more_open = !app.services.more_open;
            Task::none()
        }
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
            let had_live_requests =
                app.services.live_requests.is_some() || app.services.live_requests_busy;
            app.services.perf_selected = Some(key.clone());
            app.services.process_activity = None;
            app.services.live_requests = None;
            app.services.live_requests_busy = false;
            app.services.live_requests_next = None;
            let stopped_ticket = if had_live_requests {
                app.services.runtime.cancel_live_requests()
            } else {
                None
            };
            if let Some(ticket) = stopped_ticket {
                app.services.live_requests_ticket = ticket;
            } else {
                app.services.live_requests_ticket =
                    app.services.live_requests_ticket.saturating_add(1);
            }
            let Some(item) = pages::perf_list(&app.services)
                .into_iter()
                .find(|item| item.key == key)
            else {
                return Task::none();
            };
            let (Some(pid), Some(started_at)) = (item.pid, item.started_at) else {
                return Task::none();
            };
            let runtime = Arc::clone(&app.services.runtime);
            let result_key = key.clone();
            let activity = crate::work::perform(
                async move { runtime.process_activity(&key, pid, started_at) },
                move |result| {
                    wrap(ServicesMsg::PerfActivityLoaded {
                        key: result_key,
                        result,
                    })
                },
            );
            if had_live_requests {
                let runtime = Arc::clone(&app.services.runtime);
                Task::batch(vec![
                    activity,
                    crate::work::perform(
                        async move {
                            stopped_ticket
                                .map_or(Ok(()), |ticket| runtime.stop_live_requests(ticket))
                        },
                        |result| wrap(ServicesMsg::LiveRequestsStopped(result)),
                    ),
                ])
            } else {
                activity
            }
        }
        ServicesMsg::PerfActivityLoaded { key, result } => {
            if app.services.perf_selected.as_deref() == Some(key.as_str()) {
                app.services.process_activity = Some((key, result));
            }
            Task::none()
        }
        ServicesMsg::LiveRequestsStart {
            key,
            pid,
            port,
            started_at,
        } => {
            if app.services.perf_selected.as_deref() != Some(key.as_str()) || started_at <= 0 {
                return Task::none();
            }
            app.services.live_requests_busy = true;
            let runtime = Arc::clone(&app.services.runtime);
            let Some(request_id) = runtime.begin_live_requests() else {
                app.services.live_requests_busy = false;
                return Task::none();
            };
            app.services.live_requests_ticket = request_id;
            app.services.live_requests_next = Some(std::time::Instant::now() + ui::SAMPLE_EVERY);
            let result_key = key.clone();
            crate::work::perform(
                async move { runtime.live_requests(request_id, pid, port, started_at) },
                move |result| {
                    wrap(ServicesMsg::LiveRequestsLoaded {
                        request_id,
                        key: result_key,
                        result,
                    })
                },
            )
        }
        ServicesMsg::LiveRequestsLoaded {
            request_id,
            key,
            result,
        } => {
            if app.services.live_requests_ticket == request_id
                && app.services.perf_selected.as_deref() == Some(key.as_str())
            {
                app.services.live_requests_busy = false;
                app.services.live_requests = Some((key, result));
                if app
                    .services
                    .live_requests
                    .as_ref()
                    .is_some_and(|(_, data)| !data.closed)
                {
                    app.services.live_requests_next =
                        Some(std::time::Instant::now() + std::time::Duration::from_millis(1500));
                } else {
                    app.services.live_requests_next = None;
                }
            }
            Task::none()
        }
        ServicesMsg::StopLiveRequests => {
            app.services.live_requests_busy = false;
            app.services.live_requests_next = None;
            app.services.live_requests = None;
            let runtime = Arc::clone(&app.services.runtime);
            let ticket = runtime.cancel_live_requests();
            if let Some(ticket) = ticket {
                app.services.live_requests_ticket = ticket;
            }
            crate::work::perform(
                async move { ticket.map_or(Ok(()), |ticket| runtime.stop_live_requests(ticket)) },
                |result| wrap(ServicesMsg::LiveRequestsStopped(result)),
            )
        }
        ServicesMsg::LiveRequestsStopped(result) => {
            if let Err(error) = result {
                notice(app, &error, true);
            }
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
    if app
        .services
        .live_requests
        .as_ref()
        .is_some_and(|(_, data)| data.closed)
    {
        app.services.live_requests = None;
        app.services.live_requests_next = None;
    }
    match app.services.folder.clone() {
        // The commands are read with the package manager the person picked.
        Some(_) if !app.services.discovering && !app.services.view.manager.is_empty() => {
            super::services_view_ui::rediscover(app)
        }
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
            if app.services.view.followed.is_some() && view_ui::followed_port(app).is_none() {
                return view_ui::project_output(app);
            }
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

/// Shows a sentence under the layout; `failed` colours it as an error.
pub(super) fn notice(app: &mut App, text: &str, failed: bool) {
    app.services.notice = Some((text.to_string(), failed));
}
