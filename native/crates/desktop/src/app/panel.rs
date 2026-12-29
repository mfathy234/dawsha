//! The side panel's messages: opening and switching tabs, reading usage and accounts off the window's thread, and
//! confirming account changes.

use super::account_resume::{resume_timeouts, running_claude_tabs};
use super::account_switch::{account_suggestion, finish_account_change, watch_accounts};
use super::panes::resize_all;
use super::prefs::change_settings;
use super::sessions::SessionsMsg;
use super::{App, Layout, Msg, SettingsSection};
use crate::accounts_worker::AccountsJob;
use crate::missions_ui::quota;
use crate::panel::{Confirm, PanelTab};
use crate::services::{now_millis, AccountOp, AccountsUpdate};
use crate::sessions_prefs::SideTab;
use crate::usage_view::UsageView;
use dawsha_system::{
    plan_limit_warnings, AgentLimitEntry, AgentLimitStore, LimitDelivery, LimitWarningSettings,
    RateLimitWindow,
};
use iced::Task;
use std::path::PathBuf;
use std::time::Instant;

pub(super) fn toggle(app: &mut App) -> Task<Msg> {
    if app.layout == Layout::Panel && app.panel.tab != PanelTab::Timeline {
        let open = !app.settings.sessions.panel_open;
        return super::update(app, Msg::Sessions(SessionsMsg::PanelOpen(open)));
    }
    app.panel.open = !app.panel.open;
    invalidate_hidden_reads(app);
    let shown = if app.panel.open {
        show_tab(app)
    } else {
        app.panel.tab = PanelTab::Session;
        super::sessions::sync_side(app);
        Task::none()
    };
    resize_all(app);
    shown
}

/// Goes where a tab lives: the session's tabs in its panel, the others on their own pages.
pub(super) fn select_tab(app: &mut App, tab: PanelTab) -> Task<Msg> {
    app.panel.accounts.account_menu = None;
    match tab {
        PanelTab::Accounts => super::update(app, Msg::ManageAccounts),
        PanelTab::Usage => super::update(app, Msg::SetLayout(Layout::Usage)),
        PanelTab::Skills => super::update(app, Msg::SetLayout(Layout::Skills)),
        PanelTab::Recordings => super::update(
            app,
            Msg::Commands(super::palette::CommandMsg::OpenRecordings),
        ),
        PanelTab::Session => super::sessions::show_side(app, SideTab::InChat),
        PanelTab::InChat => super::sessions::show_side(app, SideTab::InChat),
        PanelTab::Timeline => {
            invalidate_hidden_reads(app);
            app.panel.tab = tab;
            if app.panel.open {
                resize_all(app);
                show_tab(app)
            } else {
                Task::none()
            }
        }
    }
}

fn show_tab(app: &mut App) -> Task<Msg> {
    if app.panel.tab == PanelTab::Timeline {
        super::session_timeline::tick(app, Instant::now())
    } else {
        super::sessions::read_side(app, app.settings.sessions.panel_tab)
    }
}

pub(super) fn invalidate_hidden_reads(app: &mut App) {
    app.panel.session.workers_generation = app.panel.session.workers_generation.wrapping_add(1);
    app.panel.session.workers_loading = false;
    app.panel.session.inventory_generation = app.panel.session.inventory_generation.wrapping_add(1);
    app.panel.session.inventory_loading = false;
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
    crate::work::perform(
        async move {
            rfd::AsyncFileDialog::new()
                .set_title("Export usage")
                .pick_folder()
                .await
                .map(|folder| folder.path().to_path_buf())
        },
        Msg::UsageExportPicked,
    )
}

/// Writes into the picked folder, asking first when a file of the export's name is already there.
pub(super) fn usage_export_picked(app: &mut App, picked: Option<PathBuf>) -> Task<Msg> {
    let Some(folder) = picked else {
        app.panel.usage.exporting = false;
        return Task::none();
    };
    if !dawsha_core::local_path::is_local(&folder) {
        app.panel.usage.exporting = false;
        app.panel.usage.error = Some("Network and device paths are not used.".to_owned());
        return Task::none();
    }
    let range = app.panel.usage.export_range;
    let name = dawsha_usage::csv::export_file_name(range, now_millis());
    if folder.join(&name).exists() {
        app.panel.usage.replace = Some((folder, name));
        return Task::none();
    }
    write_export(app, folder)
}

pub(super) fn usage_export_replace(app: &mut App, replace: bool) -> Task<Msg> {
    let Some((folder, _)) = app.panel.usage.replace.take() else {
        return Task::none();
    };
    if replace {
        return write_export(app, folder);
    }
    app.panel.usage.exporting = false;
    Task::none()
}

fn write_export(app: &mut App, folder: PathBuf) -> Task<Msg> {
    let locations = app.locations.usage.clone();
    let folders = app.settings.recent_folders.clone();
    let request = dawsha_usage::service::ExportRequest {
        range: app.panel.usage.export_range,
        grouping: app.panel.usage.export_grouping,
    };
    let now = now_millis();
    crate::work::perform(
        async move {
            crate::services::export_usage(locations.as_ref(), &folder, request, now, &folders)
                .map(Some)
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
    crate::work::perform(
        async move { crate::services::reveal_usage_export(&path) },
        Msg::UsageExportRevealed,
    )
}

/// The Accounts tab opened: reads the accounts and fetches every limit that is due, as Dawsha 1 does on open.
pub(super) fn accounts_read(app: &mut App) {
    if app.panel.accounts.busy {
        return;
    }
    accounts_refresh(app, true);
}

/// Asks the accounts worker to read the accounts and fetch the limits that are due. `force` is the open-tab fetch.
pub(super) fn accounts_refresh(app: &mut App, force: bool) {
    app.panel.accounts.refreshed_at = Some(Instant::now());
    let job = if app.settings.account_settings.fetch_limits {
        AccountsJob::Refresh { force }
    } else {
        AccountsJob::Read
    };
    let _ = submit_account(app, job);
}

/// Runs one account change through the accounts worker. One change waits for the one before it.
pub(super) fn accounts_act(app: &mut App, op: AccountOp) -> Option<u64> {
    if app.panel.accounts.busy {
        return None;
    }
    if let AccountOp::Remove(id) = &op {
        if let Some(why) = super::own_account::in_use(app, id) {
            app.panel.accounts.error = Some(why);
            return None;
        }
    }
    submit_account(app, AccountsJob::Change(op))
}

fn submit_account(app: &mut App, job: AccountsJob) -> Option<u64> {
    let locations = app.locations.accounts.clone();
    let accepted = match app.accounts.submit(locations, job) {
        Ok(id) => Some(id),
        Err(error) => {
            app.panel.accounts.error = Some(error);
            None
        }
    };
    app.panel.accounts.busy = app.accounts.busy();
    accepted
}

/// Collects the accounts worker's answers, runs the near-limit check, and, while Settings > Accounts is open, asks for the limits once a minute.
pub(super) fn accounts_tick(app: &mut App, now: Instant) -> Vec<Task<Msg>> {
    let mut tasks = Vec::new();
    for (request_id, reply) in app.accounts.poll() {
        tasks.push(Task::done(Msg::AccountsUpdated(request_id, reply)));
    }
    app.panel.accounts.busy = app.accounts.busy();
    let looking = app.show_settings && app.settings_section == SettingsSection::Accounts;
    if looking && app.panel.limits_due(now) {
        accounts_refresh(app, false);
    }
    if tasks.is_empty() {
        watch_accounts(app, now);
    }
    resume_timeouts(app, now);
    tasks
}

/// Asks for the Codex and Antigravity readings once a minute and hands each new reading to Missions, which checks them before it starts a worker.
pub(super) fn other_limits_tick(app: &mut App, now: Instant) -> Task<Msg> {
    if let Some(known) = app.other_limits.tick(now) {
        quota::replace_other(&app.missions.readings, &known);
        return limit_warning(app, None);
    }
    Task::none()
}

pub(super) fn accounts_updated(app: &mut App, result: Result<AccountsUpdate, String>) -> Task<Msg> {
    match result {
        Ok(mut update) => {
            let message = update.message.take();
            let warning = accounts_read_in(app, update);
            app.panel.accounts.error = None;
            app.panel.accounts.message = message;
            warning
        }
        Err(error) => {
            app.panel.accounts.error = Some(error);
            Task::none()
        }
    }
}

/// Takes in freshly read accounts: the list, the limits, and what they call for.
pub(super) fn accounts_read_in(app: &mut App, update: AccountsUpdate) -> Task<Msg> {
    quota::replace(&app.missions.readings, update.claude_limits.as_ref());
    app.panel.accounts.view = Some(update.view);
    match update.report.as_ref() {
        Some(report) => {
            account_suggestion(app, report);
            limit_warning(app, update.claude_limits.as_ref())
        }
        None => Task::none(),
    }
}

fn limit_warning(app: &mut App, claude: Option<&dawsha_accounts::LimitEntry>) -> Task<Msg> {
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
    let plan = plan_limit_warnings(
        &settings,
        &previous,
        &readings,
        app.window_focused,
        now_millis(),
    );
    limit_warnings_planned(app, plan)
}

/// Records what was warned about before anything is shown, so a second reading cannot warn again.
pub(super) fn limit_warnings_planned(
    app: &mut App,
    plan: Option<dawsha_system::LimitWarningPlan>,
) -> Task<Msg> {
    let Some(plan) = plan else {
        return Task::none();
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
    change_settings(app, |settings| settings.warned_usage_windows = warned);
    let deliveries = plan.deliveries;
    crate::work::perform(
        async move {
            let mut messages = Vec::new();
            for delivery in deliveries {
                match delivery {
                    LimitDelivery::Toast(message) => messages.push(message),
                    LimitDelivery::Desktop { body, sound, .. } => {
                        let text = dawsha_system::NotificationText {
                            title: dawsha_system::DESKTOP_TITLE.to_string(),
                            body,
                            attribution: String::new(),
                        };
                        crate::notify_toast::show(&text, !sound, 0, None)?;
                    }
                }
            }
            Ok(messages)
        },
        Msg::LimitWarningsDelivered,
    )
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
pub(super) fn ask_account(app: &mut App, confirm: Confirm) {
    if let AccountOp::Remove(id) = &confirm.op {
        if let Some(why) = super::own_account::in_use(app, id) {
            app.panel.accounts.account_menu = None;
            app.panel.accounts.error = Some(why);
            return;
        }
    }
    let tabs = matches!(confirm.op, AccountOp::Switch(_))
        .then(|| app.settings.account_settings.open_tabs == dawsha_accounts::OpenTabs::Ask)
        .filter(|ask| *ask)
        .map(|_| running_claude_tabs(app))
        .filter(|tabs| !tabs.is_empty());
    app.panel.accounts.confirm = Some(confirm);
    app.panel.accounts.account_menu = None;
    app.panel.accounts.tabs_choice = tabs;
}

pub(super) fn cancel_account(app: &mut App) {
    app.panel.accounts.confirm = None;
    app.panel.accounts.tabs_choice = None;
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
    app.panel.accounts.tabs_choice = None;
    let restart = matches!(confirm.op, AccountOp::Switch(_))
        && app.settings.account_settings.open_tabs == dawsha_accounts::OpenTabs::Restart;
    finish_account_change(app, confirm, restart);
}

/// Confirms the tab policy selected in Dawsha 1's Ask mode, then queues the account switch.
pub(super) fn confirm_account_tabs(app: &mut App, restart: bool) {
    if app.panel.accounts.busy {
        return;
    }
    let Some(confirm) = app.panel.accounts.confirm.take() else {
        return;
    };
    app.panel.accounts.tabs_choice = None;
    finish_account_change(app, confirm, restart);
}
