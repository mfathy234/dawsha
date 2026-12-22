//! The side panel's messages: opening and switching tabs, reading usage and accounts off the window's thread, and
//! confirming account changes.

use super::panes::resize_all;
use super::recordings::recordings_show;
use super::session::session_read;
use super::skills::skills_show;
use super::{App, Msg};
use crate::accounts_worker::AccountsJob;
use crate::missions_ui::quota;
use crate::panel::{Confirm, PanelTab};
use crate::services::{load_usage, now_millis, AccountOp, AccountsUpdate};
use crate::usage_view::UsageView;
use dawsha_system::{
    plan_limit_warnings, AgentLimitEntry, AgentLimitStore, LimitDelivery, LimitWarningSettings,
    RateLimitWindow,
};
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
        PanelTab::Accounts => {
            accounts_read(app);
            Task::none()
        }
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

pub(super) fn usage_export(app: &mut App) -> Task<Msg> {
    if app.panel.usage.exporting {
        return Task::none();
    }
    app.panel.usage.exporting = true;
    app.panel.usage.error = None;
    let locations = app.locations.usage.clone();
    let folders = app.settings.recent_folders.clone();
    let request = dawsha_usage::service::ExportRequest {
        range: app.panel.usage.export_range,
        grouping: app.panel.usage.export_grouping,
    };
    let now = now_millis();
    Task::perform(
        async move {
            let selected = rfd::AsyncFileDialog::new()
                .set_title("Export usage")
                .pick_folder()
                .await
                .map(|folder| folder.path().to_path_buf());
            selected.map_or(Ok(None), |folder| {
                crate::services::export_usage(locations.as_ref(), &folder, request, now, &folders)
                    .map(Some)
            })
        },
        Msg::UsageExported,
    )
}

pub(super) fn usage_exported(app: &mut App, result: Result<Option<std::path::PathBuf>, String>) {
    app.panel.usage.exporting = false;
    match result {
        Ok(Some(path)) => {
            app.panel.usage.export_file = Some(path);
            app.panel.usage.error = None;
        }
        Ok(None) => {}
        Err(error) => app.panel.usage.error = Some(error),
    }
}

pub(super) fn reveal_usage_export(app: &mut App) -> Task<Msg> {
    let Some(path) = app.panel.usage.export_file.clone() else {
        return Task::none();
    };
    Task::perform(
        async move { crate::services::reveal_usage_export(&path) },
        Msg::UsageExportRevealed,
    )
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
        limit_warning(app, None);
    }
}

pub(super) fn accounts_updated(app: &mut App, result: Result<AccountsUpdate, String>) {
    match result {
        Ok(update) => {
            quota::replace(&app.missions.readings, update.claude_limits.as_ref());
            if let Some(report) = update.report.as_ref() {
                account_suggestion(app, report);
                limit_warning(app, update.claude_limits.as_ref());
            }
            let accounts = &mut app.panel.accounts;
            accounts.view = Some(update.view);
            accounts.error = None;
            accounts.message = update.message;
        }
        Err(error) => app.panel.accounts.error = Some(error),
    }
}

fn account_suggestion(app: &mut App, report: &dawsha_accounts::AccountsReport) {
    let settings = dawsha_accounts::default_account_settings();
    let active = report
        .accounts
        .iter()
        .find(|account| Some(account.id.as_str()) == report.active_id.as_deref());
    let Some(decision) = dawsha_accounts::decide_rotation(
        &report.accounts,
        report.active_id.as_deref(),
        active.and_then(|account| account.limits.as_ref()),
        &settings,
        now_millis(),
    ) else {
        return;
    };
    if decision.action == dawsha_accounts::RotationAction::Suggest
        && app.suggestion_gate.admit(&decision)
    {
        app.account_suggestion = Some(decision);
    }
}

fn limit_warning(app: &mut App, claude: Option<&dawsha_accounts::LimitEntry>) {
    let codex = app
        .other_limits
        .known
        .as_ref()
        .and_then(|known| known.codex.as_ref());
    let store = AgentLimitStore {
        claude: claude.map(agent_entry),
        codex: codex.map(agent_entry),
    };
    let readings = dawsha_system::limit_readings(&store, now_millis());
    let previous = dawsha_system::sanitize_warned_windows(&serde_json::Value::Object(
        app.settings.warned_usage_windows.clone(),
    ));
    let settings = LimitWarningSettings {
        warn_usage_limits: app.settings.warn_usage_limits,
        notifications: app.settings.notify_needs,
        sound: false,
    };
    let Some(plan) = plan_limit_warnings(
        &settings,
        &previous,
        &readings,
        app.window_focused,
        now_millis(),
    ) else {
        return;
    };
    let warned = plan
        .warned
        .into_iter()
        .map(|(key, value)| {
            (
                key,
                serde_json::json!({
                    "resetsAt": value.resets_at,
                    "threshold": value.threshold
                }),
            )
        })
        .collect();
    crate::app::prefs::change_settings(app, |settings| settings.warned_usage_windows = warned);
    let messages: Vec<String> = plan
        .deliveries
        .into_iter()
        .filter_map(|delivery| match delivery {
            LimitDelivery::Toast(message) => Some(message),
            LimitDelivery::Desktop { body, sound, .. } => {
                let text = dawsha_system::NotificationText {
                    title: dawsha_system::DESKTOP_TITLE.to_string(),
                    body,
                    attribution: String::new(),
                };
                let _ = crate::notify_toast::show(&text, !sound, 0);
                None
            }
        })
        .collect();
    if !messages.is_empty() {
        app.limit_warning = Some(messages.join(" "));
    }
}

fn agent_entry(entry: &dawsha_accounts::LimitEntry) -> AgentLimitEntry {
    AgentLimitEntry {
        at: entry.at,
        windows: entry
            .windows
            .iter()
            .map(|window| RateLimitWindow {
                key: window.key.clone(),
                label: window.label.clone(),
                percent: window.percent,
                resets_at: window.resets_at,
                family: None,
            })
            .collect(),
    }
}

/// Asks the user to confirm a switch or removal; nothing changes until they confirm.
/// Asks the user to confirm a switch or removal; nothing changes until they confirm.
pub(super) fn ask_account(app: &mut App, confirm: Confirm) {
    app.panel.accounts.confirm = Some(confirm);
}

pub(super) fn cancel_account(app: &mut App) {
    app.panel.accounts.confirm = None;
    app.panel.accounts.confirm_add = false;
    app.panel.accounts.add_replace_id = None;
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
