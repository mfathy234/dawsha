//! Polling and command actions for the Services layout.

use super::*;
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
    pages::container_log_tick(app);
    let on_services = app.layout == Layout::Services;
    if !on_services && app.layout != Layout::Home {
        return Task::none();
    }
    app.services.runtime.set_panes(pane_roots(pane_pids(app)));
    if on_services {
        let runs = app.services.runtime.runs();
        if app.services.runs != runs {
            app.services.runs = runs;
            app.services.refresh_ask_prompt();
        }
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
