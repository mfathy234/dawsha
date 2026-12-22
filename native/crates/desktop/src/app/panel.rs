//! The side panel's messages: opening and switching tabs, reading usage and accounts off the window's thread, and
//! confirming account changes.

use super::panes::{remove_pane, resize_all};
use super::recordings::recordings_show;
use super::session::session_read;
use super::skills::skills_show;
use super::{App, Msg};
use crate::accounts_worker::AccountsJob;
use crate::missions_ui::quota;
use crate::pane::Kind;
use crate::panel::{ClaudeResumeTab, Confirm, PanelTab};
use crate::services::{load_usage, now_millis, AccountOp, AccountsUpdate};
use crate::usage_view::UsageView;
use dawsha_core::message::Message;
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

/// Opens the Accounts panel from the optional top-bar account entry.
pub(super) fn open_account_switcher(app: &mut App) -> Task<Msg> {
    app.panel.tab = PanelTab::Accounts;
    if app.panel.open {
        accounts_read(app);
        Task::none()
    } else {
        toggle(app)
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

/// Collects the accounts worker's answers and, while the Accounts tab is open, asks for the limits once a minute.
pub(super) fn accounts_tick(app: &mut App, now: Instant) -> Vec<Task<Msg>> {
    let mut tasks = Vec::new();
    for (request_id, reply) in app.accounts.poll() {
        tasks.push(Task::done(Msg::AccountsUpdated(request_id, reply)));
    }
    app.panel.accounts.busy = app.accounts.busy();
    if app.panel.limits_due(now) {
        accounts_refresh(app, false);
    }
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
        Ok(update) => {
            quota::replace(&app.missions.readings, update.claude_limits.as_ref());
            let warning = if let Some(report) = update.report.as_ref() {
                account_suggestion(app, report);
                limit_warning(app, update.claude_limits.as_ref())
            } else {
                Task::none()
            };
            let accounts = &mut app.panel.accounts;
            accounts.view = Some(update.view);
            accounts.error = None;
            accounts.message = update.message;
            warning
        }
        Err(error) => {
            app.panel.accounts.error = Some(error);
            Task::none()
        }
    }
}

fn account_suggestion(app: &mut App, report: &dawsha_accounts::AccountsReport) {
    let settings = app.settings.account_settings.clone();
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
    let auto_switch = decision.action == dawsha_accounts::RotationAction::Switch
        && dawsha_accounts::switches_automatically(&settings, &decision);
    if auto_switch {
        let restart = settings.open_tabs == dawsha_accounts::OpenTabs::Restart;
        if finish_account_change(
            app,
            Confirm {
                op: AccountOp::Switch(decision.to_id.clone()),
                label: decision.to_id.clone(),
            },
            restart,
        ) {
            return;
        }
    }
    if app.suggestion_gate.admit(&decision) {
        app.account_suggestion = Some(decision);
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
    let focused = app.window_focused;
    let now = now_millis();
    Task::perform(
        async move { plan_limit_warnings(&settings, &previous, &readings, focused, now) },
        Msg::LimitWarningsPlanned,
    )
}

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
    app.settings.warned_usage_windows = warned;
    let settings_text = crate::settings::to_json(&app.settings);
    let settings_file = app.settings_file.clone();
    Task::perform(
        async move {
            if let Some(path) = settings_file {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|_| "The warned limit settings could not be saved.".to_string())?;
                }
                std::fs::write(path, settings_text)
                    .map_err(|_| "The warned limit settings could not be saved.".to_string())?;
            }
            let mut messages = Vec::new();
            for delivery in plan.deliveries {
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
/// Asks the user to confirm a switch or removal; nothing changes until they confirm.
pub(super) fn ask_account(app: &mut App, confirm: Confirm) {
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

/// Confirms the tab policy selected in Electron's Ask mode, then queues the account switch.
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

fn finish_account_change(app: &mut App, confirm: Confirm, restart: bool) -> bool {
    let tabs = if restart && matches!(confirm.op, AccountOp::Switch(_)) {
        running_claude_tabs(app)
    } else {
        Vec::new()
    };
    if let Some(request_id) = accounts_act(app, confirm.op) {
        if !tabs.is_empty() {
            app.panel.accounts.restart_after_switch = Some((request_id, tabs));
        }
        true
    } else {
        false
    }
}

fn running_claude_tabs(app: &App) -> Vec<ClaudeResumeTab> {
    app.panes
        .iter()
        .filter(|pane| pane.kind == Kind::Claude && !pane.ended())
        .map(|pane| ClaudeResumeTab {
            session: pane.snapshot.session,
            conversation: pane.agent_session.clone(),
            cwd: pane
                .launch
                .as_ref()
                .map(|launch| launch.cwd.clone())
                .filter(|cwd| !cwd.is_empty())
                .or_else(|| app.settings.folder.clone())
                .unwrap_or_default(),
        })
        .collect()
}

/// Replaces each selected Claude terminal with a resume launch after its account switch succeeded.
pub(super) fn restart_account_tabs(app: &mut App, tabs: Vec<ClaudeResumeTab>) {
    let Some(launcher) = super::LAUNCHERS
        .iter()
        .position(|(kind, _, _)| *kind == Kind::Claude)
    else {
        app.status =
            "Claude Code could not be restarted because its launcher is unavailable.".into();
        return;
    };
    for tab in tabs {
        let Some(index) = super::position(app, tab.session) else {
            continue;
        };
        let matched = app.panes[index].agent_session.clone();
        if tab
            .conversation
            .as_ref()
            .zip(matched.as_ref())
            .is_some_and(|(expected, current)| expected != current)
        {
            continue;
        }
        let current = matched.or(tab.conversation);
        app.send(Message::Kill {
            session: tab.session,
        });
        remove_pane(app, index);
        super::launch::spawn_launcher(
            app,
            launcher,
            current.map_or_else(
                || vec!["--continue".to_string()],
                |conversation| {
                    dawsha_agents::scan::resume_args(
                        dawsha_agents::scan::Agent::Claude,
                        &conversation,
                    )
                },
            ),
            tab.cwd,
        );
    }
}
