//! The side panel's messages: opening and switching tabs, reading usage and accounts off the window's thread, and
//! confirming account changes.

use super::panes::resize_all;
use super::recordings::recordings_show;
use super::session::session_read;
use super::skills::skills_show;
use super::{App, Msg};
use crate::panel::{Confirm, PanelTab};
use crate::services::{load_usage, now_millis, run_accounts, AccountOp, AccountsUpdate};
use crate::usage_view::UsageView;
use iced::Task;
use std::time::Instant;

pub(super) fn toggle(app: &mut App) -> Task<Msg> {
    app.panel.open = !app.panel.open;
    resize_all(app);
    if app.panel.open {
        show_tab(app)
    } else {
        Task::none()
    }
}

pub(super) fn select_tab(app: &mut App, tab: PanelTab) -> Task<Msg> {
    app.panel.tab = tab;
    if app.panel.open {
        show_tab(app)
    } else {
        Task::none()
    }
}

fn show_tab(app: &mut App) -> Task<Msg> {
    match app.panel.tab {
        PanelTab::Accounts => accounts_read(app),
        PanelTab::Usage => usage_read(app),
        PanelTab::Skills => skills_show(app),
        PanelTab::Session => session_read(app),
        PanelTab::Recordings => recordings_show(app),
    }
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

fn accounts_read(app: &mut App) -> Task<Msg> {
    if app.panel.accounts.busy {
        return Task::none();
    }
    run_accounts_task(app, None)
}

/// Runs one account change, or reads the accounts when `op` is None, off the window's thread. One runs at a time.
pub(super) fn accounts_act(app: &mut App, op: AccountOp) -> Task<Msg> {
    if app.panel.accounts.busy {
        return Task::none();
    }
    run_accounts_task(app, Some(op))
}

fn run_accounts_task(app: &mut App, op: Option<AccountOp>) -> Task<Msg> {
    app.panel.accounts.busy = true;
    let locations = app.locations.accounts.clone();
    let now = now_millis();
    Task::perform(
        async move { run_accounts(locations.as_ref(), op.as_ref(), now) },
        Msg::AccountsUpdated,
    )
}

pub(super) fn accounts_updated(app: &mut App, result: Result<AccountsUpdate, String>) {
    let accounts = &mut app.panel.accounts;
    accounts.busy = false;
    match result {
        Ok(update) => {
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
pub(super) fn confirm_account(app: &mut App) -> Task<Msg> {
    if app.panel.accounts.busy || app.panel.accounts.confirm.is_none() {
        return Task::none();
    }
    let Some(confirm) = app.panel.accounts.confirm.take() else {
        return Task::none();
    };
    accounts_act(app, confirm.op)
}
