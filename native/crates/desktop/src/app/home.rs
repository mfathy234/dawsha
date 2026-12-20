//! Home's messages: reloading the recap and the usage off the window's thread, at most every `REFRESH_EVERY` while Home
//! shows, and opening a session's pane from its card.

use super::panes::resize_all;
use super::{update, App, Layout, Msg};
use crate::home_data::{load_home, work_service, HomeLoad};
use crate::services::now_millis;
use iced::Task;
use std::sync::Arc;
use std::time::Instant;

/// Reloads Home's data unless a reload is already running.
pub(super) fn home_read(app: &mut App) -> Task<Msg> {
    if app.home.loading {
        return Task::none();
    }
    app.home.loading = true;
    app.home.gate.mark(Instant::now());
    if app.home.work.is_none() {
        app.home.work = work_service(app.locations.sessions.clone()).map(Arc::new);
    }
    let work = app.home.work.clone();
    let usage = app.locations.usage.clone();
    let folders = app.settings.recent_folders.clone();
    let now = now_millis();
    Task::perform(
        async move { load_home(work.as_deref(), usage.as_ref(), now, &folders) },
        Msg::HomeLoaded,
    )
}

/// Reloads Home on the tick when it is showing and its last reload is old enough.
pub(super) fn home_tick(app: &mut App) -> Task<Msg> {
    if app.layout == Layout::Home && app.home.gate.due(Instant::now()) {
        home_read(app)
    } else {
        Task::none()
    }
}

/// A reload finished: each of the recap and the usage takes its new data or keeps its error.
pub(super) fn home_loaded(app: &mut App, load: HomeLoad) {
    app.home.loading = false;
    match load.recap {
        Ok(recap) => {
            app.home.recap = Some(recap);
            app.home.recap_error = None;
        }
        Err(error) => app.home.recap_error = Some(error),
    }
    match load.usage {
        Ok(usage) => {
            app.home.usage = Some(usage);
            app.home.usage_error = None;
        }
        Err(error) => app.home.usage_error = Some(error),
    }
}

/// A session card was clicked: its pane opens in the grid and takes the focus.
pub(super) fn home_open(app: &mut App, pane: usize) -> Task<Msg> {
    if pane >= app.panes.len() {
        return Task::none();
    }
    app.layout = Layout::Grid;
    resize_all(app);
    update(app, Msg::Focus(pane))
}
