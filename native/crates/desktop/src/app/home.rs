//! Home's messages: reloading the recap, the usage and the pull requests off the window's thread, at most every
//! `REFRESH_EVERY` (and `PR_REFRESH_EVERY`) while Home shows, typing a quick reply into a waiting session, and opening a
//! session's pane from its card.

use super::panel::accounts_refresh;
use super::panes::resize_all;
use super::{update, App, Layout, Msg};
use crate::home_data::{load_home, work_service, HomeLoad};
use crate::home_pr_load::{load_pull_requests, PrLoad};
use crate::services::now_millis;
use dawsha_core::message::Message;
use iced::Task;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often Home asks the accounts for their limits while it shows.
const LIMITS_EVERY: Duration = Duration::from_secs(60);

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

/// Reads the open pull requests unless a read is already running or the last one is less than a minute old.
pub(super) fn pr_read(app: &mut App) -> Task<Msg> {
    let now = Instant::now();
    if app.home.pr_loading || !app.home.pr_gate.due(now) {
        return Task::none();
    }
    app.home.pr_loading = true;
    app.home.pr_gate.mark(now);
    let user_data = app
        .locations
        .accounts
        .as_ref()
        .map(|locations| locations.user_data.clone());
    let folders = app.settings.recent_folders.clone();
    Task::perform(
        async move { load_pull_requests(user_data.as_deref(), &folders) },
        Msg::HomePrLoaded,
    )
}

/// Home was opened: its recap, usage and pull requests are read now, and the accounts' limits are asked for.
pub(super) fn home_show(app: &mut App) -> Task<Msg> {
    let reads = home_read(app);
    let prs = pr_read(app);
    limits_refresh(app, Instant::now());
    Task::batch([reads, prs])
}

/// Reloads Home on the tick when it is showing: the recap and usage every few seconds, the pull requests and the limits
/// on their own minute.
pub(super) fn home_tick(app: &mut App) -> Task<Msg> {
    if app.layout != Layout::Home {
        return Task::none();
    }
    let now = Instant::now();
    let reads = if app.home.gate.due(now) {
        home_read(app)
    } else {
        Task::none()
    };
    let prs = pr_read(app);
    limits_refresh(app, now);
    Task::batch([reads, prs])
}

/// Asks the accounts for their limits when the last ask is a minute old or more and no change is running.
fn limits_refresh(app: &mut App, now: Instant) {
    let due = !app.panel.accounts.busy
        && app
            .panel
            .accounts
            .refreshed_at
            .is_none_or(|at| now.duration_since(at) >= LIMITS_EVERY);
    if due {
        accounts_refresh(app, false);
    }
}

/// A reload finished: each of the recap, the timeline and the usage takes its new data or keeps its error.
pub(super) fn home_loaded(app: &mut App, load: HomeLoad) {
    app.home.loading = false;
    match load.recap {
        Ok(recap) => {
            app.home.recap = Some(recap);
            app.home.recap_error = None;
        }
        Err(error) => app.home.recap_error = Some(error),
    }
    match load.day {
        Ok(items) => {
            app.home.day = items;
            app.home.day_error = None;
        }
        Err(error) => app.home.day_error = Some(error),
    }
    match load.usage {
        Ok(usage) => {
            app.home.usage = Some(usage);
            app.home.usage_error = None;
        }
        Err(error) => app.home.usage_error = Some(error),
    }
}

/// The pull request read finished.
pub(super) fn pr_loaded(app: &mut App, load: PrLoad) {
    app.home.pr_loading = false;
    app.home.pr = Some(load);
}

/// A quick reply was clicked: its bytes go to the session's pane, the same way typed keys do.
pub(super) fn home_answer(app: &mut App, pane: usize, bytes: Vec<u8>) -> Task<Msg> {
    if let Some(target) = app.panes.get(pane).filter(|target| !target.ended()) {
        let session = target.snapshot.session;
        app.send(Message::Input { session, bytes });
    }
    Task::none()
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
