//! The side panel's messages: opening and switching tabs, reading usage and accounts off the window's thread, and
//! confirming account changes.

use super::panes::resize_all;
use super::recordings::recordings_show;
use super::session::{inventory_read, session_read, workers_read};
use super::skills::skills_show;
use super::{App, Msg};
use crate::accounts_worker::AccountsJob;
use crate::missions_ui::quota;
use crate::panel::{Confirm, PanelTab};
use crate::services::{load_usage, now_millis, AccountOp, AccountsUpdate};
use crate::usage_view::UsageView;
use iced::Task;
use std::time::Instant;

pub(super) fn toggle(app: &mut App) -> Task<Msg> {
    app.panel.open = !app.panel.open;
    invalidate_hidden_reads(app);
    resize_all(app);
    if app.panel.open {
        show_tab(app)
    } else {
        Task::none()
    }
}

pub(super) fn select_tab(app: &mut App, tab: PanelTab) -> Task<Msg> {
    if app.panel.tab != tab {
        invalidate_hidden_reads(app);
    }
    app.panel.tab = tab;
    if app.panel.open {
        show_tab(app)
    } else {
        Task::none()
    }
}

fn show_tab(app: &mut App) -> Task<Msg> {
    match app.panel.tab {
        PanelTab::Accounts => {
            accounts_read(app);
            Task::none()
        }
        PanelTab::Usage => usage_read(app),
        PanelTab::Skills => skills_show(app),
        PanelTab::Session => session_read(app),
        PanelTab::InChat => {
            Task::batch([session_read(app), workers_read(app), inventory_read(app)])
        }
        PanelTab::Recordings => recordings_show(app),
    }
}

fn invalidate_hidden_reads(app: &mut App) {
    app.panel.session.workers_generation = app.panel.session.workers_generation.wrapping_add(1);
    app.panel.session.workers_loading = false;
    app.panel.session.inventory_generation = app.panel.session.inventory_generation.wrapping_add(1);
    app.panel.session.inventory_loading = false;
}

pub(super) fn usage_read(app: &mut App) -> Task<Msg> {
    if app.panel.usage.loading {
        return Task::none();
    }
    app.panel.usage.loading = true;
    let locations = app.locations.usage.clone();
    let now = now_millis();
    let folders = app.settings.recent_folders.clone();
    Task::perform(
        async move { load_usage(locations.as_ref(), now, &folders) },
        Msg::UsageLoaded,
    )
}

pub(super) fn usage_loaded(app: &mut App, result: Result<UsageView, String>) {
    let usage = &mut app.panel.usage;
    usage.loading = false;
    usage.loaded_at = Some(Instant::now());
    match result {
        Ok(view) => {
            usage.view = Some(view);
            usage.error = None;
        }
        Err(error) => usage.error = Some(error),
    }
}

/// The Accounts tab opened: reads the accounts and fetches every limit that is due, as Electron does on open.
fn accounts_read(app: &mut App) {
    if app.panel.accounts.busy {
        return;
    }
    accounts_refresh(app, true);
}

/// Asks the accounts worker to read the accounts and fetch the limits that are due. `force` is the open-tab fetch.
pub(super) fn accounts_refresh(app: &mut App, force: bool) {
    app.panel.accounts.refreshed_at = Some(Instant::now());
    submit_account(app, AccountsJob::Refresh { force });
}

/// Runs one account change through the accounts worker. One change waits for the one before it.
pub(super) fn accounts_act(app: &mut App, op: AccountOp) {
    if app.panel.accounts.busy {
        return;
    }
    submit_account(app, AccountsJob::Change(op));
}

fn submit_account(app: &mut App, job: AccountsJob) {
    let locations = app.locations.accounts.clone();
    if let Err(error) = app.accounts.submit(locations, job) {
        app.panel.accounts.error = Some(error);
    }
    app.panel.accounts.busy = app.accounts.busy();
}

/// Collects the accounts worker's answers and, while the Accounts tab is open, asks for the limits once a minute.
pub(super) fn accounts_tick(app: &mut App, now: Instant) {
    for reply in app.accounts.poll() {
        accounts_updated(app, reply);
    }
    app.panel.accounts.busy = app.accounts.busy();
    if app.panel.limits_due(now) {
        accounts_refresh(app, false);
    }
}

/// Asks for the Codex and Antigravity readings once a minute and hands each new reading to Missions, which checks them before it starts a worker.
pub(super) fn other_limits_tick(app: &mut App, now: Instant) {
    if let Some(known) = app.other_limits.tick(now) {
        quota::replace_other(&app.missions.readings, &known);
    }
}

pub(super) fn accounts_updated(app: &mut App, result: Result<AccountsUpdate, String>) {
    let accounts = &mut app.panel.accounts;
    match result {
        Ok(update) => {
            quota::replace(&app.missions.readings, update.claude_limits.as_ref());
            accounts.view = Some(update.view);
            accounts.error = None;
            accounts.message = update.message;
        }
        Err(error) => accounts.error = Some(error),
    }
}

/// Asks the user to confirm a switch or removal; nothing changes until they confirm.
/// Asks the user to confirm a switch or removal; nothing changes until they confirm.
pub(super) fn ask_account(app: &mut App, confirm: Confirm) {
    app.panel.accounts.confirm = Some(confirm);
}

pub(super) fn cancel_account(app: &mut App) {
    app.panel.accounts.confirm = None;
}

/// Runs the confirmed change. While a read or another change is running the question stays open, so it can be confirmed then.
pub(super) fn confirm_account(app: &mut App) {
    if app.panel.accounts.busy || app.panel.accounts.confirm.is_none() {
        return;
    }
    let Some(confirm) = app.panel.accounts.confirm.take() else {
        return;
    };
    accounts_act(app, confirm.op);
}
