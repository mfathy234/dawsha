//! The Services pages' messages: the page on screen, the Docker containers and their logs, the Performance samples, the local
//! commands and their removal. Each read or save runs off the window's thread, and saved commands are written to the settings.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use dawsha_services::live_sampler::LiveSnapshot;
use dawsha_services::service_history::Reading;
use dawsha_services::service_resources::Container;
use iced::Task;

use super::prefs::change_settings;
use super::services_ui::{notice, refresh, wrap};
use super::{App, Msg};
use crate::services_pages::{
    local_command, local_with, local_without, new_local_id, perf_items_of, remove_local_ask,
    PerfItem,
};
use crate::services_ui::{self as ui, LocalDraft, Msg as ServicesMsg, Page};

/// The message shown when the local command was removed.
const REMOVED: &str = "Removed the local command.";

static LOCAL_SEQ: AtomicU64 = AtomicU64::new(0);

/// The Performance list for the current ports and containers.
pub(super) fn perf_list(state: &ui::ServicesState) -> Vec<PerfItem> {
    perf_items_of(state.ports.as_ref(), &state.containers)
}

/// Shows a page; the pages that list containers read them at once.
pub(super) fn page(app: &mut App, page: Page) -> Task<Msg> {
    let stop_http = page != Page::Performance
        && (app.services.live_requests.is_some() || app.services.live_requests_busy);
    if stop_http {
        let runtime = Arc::clone(&app.services.runtime);
        let ticket = runtime.cancel_live_requests();
        app.services.live_requests = None;
        app.services.live_requests_busy = false;
        app.services.live_requests_next = None;
        if let Some(ticket) = ticket {
            app.services.live_requests_ticket = ticket;
        }
    }
    let before = app.services.page;
    if !matches!(page, Page::Containers | Page::Logs) {
        app.services.runtime.stop_container_log();
    }
    if page == Page::Overview && app.services.container_id.is_some() {
        app.services.container_id = None;
        app.services.container_log = None;
    }
    if page == Page::Containers && app.services.view.followed.is_some() {
        app.services.view.followed = None;
        app.services.view.run_filter.clear();
    }
    if matches!(page, Page::Containers | Page::Logs)
        && !matches!(before, Page::Containers | Page::Logs)
    {
        if let Some(id) = &app.services.container_id {
            app.services.runtime.start_container_log(id);
        }
    }
    app.services.view.stamp = 0;
    app.services.view.agent_menu = None;
    if page != Page::Databases && app.layout == super::Layout::Databases {
        app.layout = super::Layout::Services;
    }
    app.services.page = page;
    app.services.more_open = false;
    if page == Page::Databases {
        return super::db::load(app);
    }
    // Reached from the Databases rail entry, the screen may not have read a project yet.
    if app.services.folder.is_none() && !stop_http {
        return super::services_ui::services_show(app);
    }
    if matches!(page, Page::Containers | Page::Performance) {
        let read = containers_read(app);
        if stop_http {
            let runtime = Arc::clone(&app.services.runtime);
            let ticket = app.services.live_requests_ticket;
            return Task::batch(vec![
                read,
                crate::work::perform(
                    async move { runtime.stop_live_requests(ticket) },
                    |result| wrap(ServicesMsg::LiveRequestsStopped(result)),
                ),
            ]);
        }
        return read;
    }
    if stop_http {
        let runtime = Arc::clone(&app.services.runtime);
        let ticket = app.services.live_requests_ticket;
        return crate::work::perform(
            async move { runtime.stop_live_requests(ticket) },
            |result| wrap(ServicesMsg::LiveRequestsStopped(result)),
        );
    }
    Task::none()
}

fn containers_read(app: &mut App) -> Task<Msg> {
    if app.services.containers_busy {
        return Task::none();
    }
    app.services.containers_busy = true;
    app.services.containers_next = Some(Instant::now() + ui::CONTAINERS_EVERY);
    let runtime = Arc::clone(&app.services.runtime);
    crate::work::perform(async move { runtime.containers() }, |result| {
        wrap(ServicesMsg::Containers(result))
    })
}

/// Reads the containers again while a page that shows them is on screen and the throttle has passed.
pub(super) fn containers_tick(app: &mut App, now: Instant) -> Task<Msg> {
    let shown = matches!(app.services.page, Page::Containers | Page::Performance);
    if shown
        && ui::due(
            app.services.containers_next,
            now,
            app.services.containers_busy,
        )
    {
        return containers_read(app);
    }
    Task::none()
}

/// The containers were read: they replace the list, or the reason Docker gave is kept.
pub(super) fn containers(app: &mut App, result: Result<Vec<Container>, String>) -> Task<Msg> {
    app.services.containers_busy = false;
    match result {
        Ok(list) => {
            app.services.containers = list;
            app.services.docker_error = None;
            if app.services.container_id.as_ref().is_some_and(|id| {
                !app.services
                    .containers
                    .iter()
                    .any(|container| &container.id == id)
            }) {
                app.services.runtime.stop_container_log();
                app.services.container_id = None;
                app.services.container_log = None;
            }
        }
        Err(error) => {
            app.services.containers.clear();
            app.services.docker_error = Some(error);
        }
    }
    Task::none()
}

/// Starts following a container's log in the background.
pub(super) fn view_container(app: &mut App, id: String) -> Task<Msg> {
    app.services.container_id = Some(id.clone());
    app.services.container_log = Some(Ok(String::new()));
    let runtime = Arc::clone(&app.services.runtime);
    runtime.start_container_log(&id);
    Task::none()
}

/// Copies newly arrived lines into the view state.
pub(super) fn container_log_tick(app: &mut App) {
    if app.services.container_id.is_some() {
        app.services.container_log = Some(app.services.runtime.container_log_snapshot());
    }
}

/// A container's log was read; it is kept only while that container is still the one shown.
pub(super) fn container_log(app: &mut App, id: &str, result: Result<String, String>) -> Task<Msg> {
    if app.services.container_id.as_deref() == Some(id) {
        app.services.container_log = Some(result);
    }
    Task::none()
}

/// Reads the Performance samples of every item: each dev server's process and each running container.
pub(super) fn sample_performance(app: &mut App) -> Option<Task<Msg>> {
    let items = perf_list(&app.services);
    if items.is_empty() {
        return None;
    }
    let pids: Vec<u32> = items.iter().filter_map(|item| item.pid).collect();
    let containers: Vec<String> = items
        .iter()
        .filter_map(|item| item.container_id.clone())
        .collect();
    app.services.sample_busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    let at = ui::now_millis();
    let sample = crate::work::perform(
        async move {
            let live = runtime.sample(&pids, &containers);
            readings_of(&items, &live)
        },
        move |readings| wrap(ServicesMsg::Sampled { at, readings }),
    );
    let mut tasks = vec![sample];
    if let Some(item) = perf_list(&app.services)
        .into_iter()
        .find(|item| Some(&item.key) == app.services.perf_selected.as_ref())
    {
        if let (Some(pid), Some(started_at)) = (item.pid, item.started_at) {
            let runtime = Arc::clone(&app.services.runtime);
            let key = item.key;
            let request_key = key.clone();
            tasks.push(crate::work::perform(
                async move { runtime.process_activity(&request_key, pid, started_at) },
                move |result| wrap(ServicesMsg::PerfActivityLoaded { key, result }),
            ));
        }
    }
    Some(Task::batch(tasks))
}

/// The CPU and memory of each item, matched to its process or to its container by the id's first twelve characters.
fn readings_of(items: &[PerfItem], live: &LiveSnapshot) -> Vec<Reading> {
    items
        .iter()
        .filter_map(|item| {
            let found = match (item.pid, item.container_id.as_deref()) {
                (Some(pid), _) => live
                    .processes
                    .iter()
                    .find(|process| process.pid == pid)
                    .map(|process| (process.memory_mb, process.cpu)),
                (None, Some(id)) => live
                    .containers
                    .iter()
                    .find(|container| {
                        let prefix: String = container.id.chars().take(12).collect();
                        id.starts_with(&prefix)
                    })
                    .map(|container| (container.memory_mb, container.cpu)),
                (None, None) => None,
            };
            found.map(|(memory_mb, cpu)| Reading {
                key: item.key.clone(),
                memory_mb,
                cpu,
            })
        })
        .collect()
}

pub(super) fn save_local(app: &mut App) -> Task<Msg> {
    let Some((folder, existing)) = app
        .services
        .discovered
        .as_ref()
        .map(|found| (found.folder.clone(), found.local.clone()))
    else {
        return Task::none();
    };
    let seq = LOCAL_SEQ.fetch_add(1, Ordering::Relaxed);
    let edited = app.services.view.editing.clone();
    let id = edited.unwrap_or_else(|| new_local_id(ui::now_millis(), seq));
    let command = match local_command(&app.services.draft, &id) {
        Ok(command) => command,
        Err(error) => {
            notice(app, &error, true);
            return Task::none();
        }
    };
    let name = command.name.clone();
    let next = local_with(&local_without(&existing, &command.id), command);
    app.services.busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    crate::work::perform(
        async move {
            runtime
                .save_local(&folder, &next)
                .map(|()| format!("Saved {name}."))
                .map_err(|error| error.message().to_string())
        },
        |result| wrap(ServicesMsg::LocalSaved(result)),
    )
}

/// The local commands were saved: the settings keep them, and the folder is read again so the run list shows them.
pub(super) fn local_saved(app: &mut App, result: Result<String, String>) -> Task<Msg> {
    app.services.busy = false;
    match result {
        Ok(text) => {
            app.services.draft = LocalDraft::default();
            app.services.view.editing = None;
            let overrides = app.services.runtime.overrides();
            change_settings(app, |settings| settings.run_commands = overrides);
            notice(app, &text, false);
            refresh(app)
        }
        Err(error) => {
            notice(app, &error, true);
            Task::none()
        }
    }
}

pub(super) fn ask_remove_local(app: &mut App, id: &str) {
    let command = app
        .services
        .discovered
        .as_ref()
        .and_then(|found| found.local.iter().find(|command| command.id == id).cloned());
    if let Some(command) = command {
        app.services.ask = Some(remove_local_ask(&command));
    }
}

/// Removes one local command once the person confirmed it; the others are saved as they were.
pub(super) fn remove_local(app: &mut App, id: &str) -> Task<Msg> {
    let Some((folder, existing)) = app
        .services
        .discovered
        .as_ref()
        .map(|found| (found.folder.clone(), found.local.clone()))
    else {
        return Task::none();
    };
    let next = local_without(&existing, id);
    app.services.busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    crate::work::perform(
        async move {
            runtime
                .save_local(&folder, &next)
                .map(|()| REMOVED.to_string())
                .map_err(|error| error.message().to_string())
        },
        |result| wrap(ServicesMsg::LocalSaved(result)),
    )
}
