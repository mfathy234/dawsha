//! Polling and command actions for the Services layout.

use super::*;
use crate::app::services_view_ui as view_ui;
use crate::services_pages::pane_roots;
use std::time::Instant;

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
pub fn services_tick(app: &mut App, now: Instant) -> Task<Msg> {
    let on_services = app.layout == Layout::Services;
    let mut tasks = Vec::new();
    if !on_services {
        if let Some(log) = app.services.service_log.take() {
            app.services.runtime.release_service_log(log.owner, &log.id);
        }
        app.services.service_log_request = None;
        app.services.service_log_next = None;
        app.services.service_log_busy = false;
        if app.services.live_requests.is_some() || app.services.live_requests_busy {
            let runtime = Arc::clone(&app.services.runtime);
            let ticket = runtime.cancel_live_requests();
            if let Some(ticket) = ticket {
                app.services.live_requests_ticket = ticket;
            }
            tasks.push(crate::work::perform(
                async move { ticket.map_or(Ok(()), |ticket| runtime.stop_live_requests(ticket)) },
                |result| wrap(ServicesMsg::LiveRequestsStopped(result)),
            ));
            app.services.live_requests_next = None;
            app.services.live_requests_busy = false;
            app.services.live_requests = None;
        }
    }
    if !on_services && app.layout != Layout::Home && !app.panel.chat_shown() {
        return Task::batch(tasks);
    }
    app.services.runtime.set_panes(pane_roots(pane_pids(app)));
    if on_services {
        app.services.runs = app.services.runtime.runs();
    }
    if ui::due(app.services.ports_next, now, app.services.ports_busy) {
        app.services.ports_busy = true;
        app.services.ports_next = Some(now + ui::PORTS_EVERY);
        tasks.push(read_ports(app, false));
    }
    if on_services {
        let sampling_enabled =
            app.services.page != Page::Performance || app.services.performance.sampling_enabled();
        if app.services.page == Page::Performance
            && sampling_enabled
            && ui::due(app.services.sample_next, now, app.services.sample_busy)
        {
            app.services.sample_next = Some(now + ui::SAMPLE_EVERY);
            tasks.extend(pages::sample_performance(app));
        }
        tasks.extend(view_ui::tick(app, now));
        tasks.push(pages::containers_tick(app, now));
        if app.services.page == Page::Performance
            && ui::due(
                app.services.live_requests_next,
                now,
                app.services.live_requests_busy,
            )
        {
            if let Some((key, snapshot)) = app.services.live_requests.as_ref() {
                if !snapshot.closed {
                    if let Some(item) = pages::perf_list(&app.services)
                        .into_iter()
                        .find(|item| item.key == *key)
                    {
                        if let (Some(pid), Some(port), Some(started_at)) =
                            (item.pid, item.port, item.started_at)
                        {
                            app.services.live_requests_busy = true;
                            let runtime = Arc::clone(&app.services.runtime);
                            let result_key = key.clone();
                            let request_id = app.services.live_requests_ticket;
                            tasks.push(crate::work::perform(
                                async move { runtime.live_requests(request_id, pid, port, started_at) },
                                move |result| wrap(ServicesMsg::LiveRequestsLoaded {
                                    request_id,
                                    key: result_key,
                                    result,
                                }),
                            ));
                        }
                    }
                }
                let still_listed = pages::perf_list(&app.services)
                    .iter()
                    .any(|item| item.key == *key);
                if !still_listed {
                    let runtime = Arc::clone(&app.services.runtime);
                    let ticket = runtime.cancel_live_requests();
                    if let Some(ticket) = ticket {
                        app.services.live_requests_ticket = ticket;
                        tasks.push(crate::work::perform(
                            async move { runtime.stop_live_requests(ticket) },
                            |result| wrap(ServicesMsg::LiveRequestsStopped(result)),
                        ));
                    }
                    app.services.live_requests = None;
                    app.services.live_requests_next = None;
                    app.services.live_requests_busy = false;
                }
            }
        }
        if ui::due(
            app.services.service_log_next,
            now,
            app.services.service_log_busy,
        ) {
            if let Some(log) = app.services.service_log.as_ref() {
                let owner = log.owner;
                let id = log.id.clone();
                let offset = log.offset;
                let runtime = Arc::clone(&app.services.runtime);
                app.services.service_log_busy = true;
                app.services.service_log_next = Some(now + std::time::Duration::from_millis(1500));
                let result_id = id.clone();
                tasks.push(crate::work::perform(
                    async move { runtime.read_service_log(owner, &id, offset) },
                    move |result| {
                        wrap(ServicesMsg::ServiceLogRead {
                            id: result_id,
                            result,
                        })
                    },
                ));
            }
        }
    }
    Task::batch(tasks)
}

fn read_ports(app: &App, force: bool) -> Task<Msg> {
    let runtime = Arc::clone(&app.services.runtime);
    crate::work::perform(async move { runtime.ports(force) }, |result| {
        wrap(ServicesMsg::Ports(result))
    })
}
