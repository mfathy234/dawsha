//! Switching accounts: the near-limit check, asking for the switch, and what is said when it answers.

use super::account_resume::{restart_account_tabs, running_claude_tabs};
use super::panel::accounts_act;
use super::{App, Msg};
use crate::accounts_worker::AccountsJob;
use crate::panel::{AccountNotice, Confirm, PendingSwitch};
use crate::services::{now_millis, AccountOp, AccountsUpdate};
use dawsha_accounts::{AccountsReport, NearLimit, OpenTabs, RotationDecision};
use iced::Task;
use std::time::{Duration, Instant};

/// How often the near-limit check reads the accounts, as Dawsha 1 does.
const ROTATION_EVERY: Duration = Duration::from_secs(10);
/// How often the limits are fetched when nothing watches them for a switch.
const LIMITS_EVERY: Duration = Duration::from_secs(60);

/// Reads the accounts in the background when a check is due, whether or not the Accounts tab is open.
pub(super) fn watch_accounts(app: &mut App, now: Instant) {
    let settings = &app.settings.account_settings;
    let every = if settings.near_limit != NearLimit::Off {
        ROTATION_EVERY
    } else if settings.fetch_limits {
        LIMITS_EVERY
    } else {
        return;
    };
    if !app.panel.watch_due(now, every) {
        return;
    }
    let job = if settings.fetch_limits {
        AccountsJob::Refresh { force: false }
    } else {
        AccountsJob::Read
    };
    app.panel.accounts.watched_at = Some(now);
    let locations = app.locations.accounts.clone();
    app.panel.accounts.watch_id = app.accounts.submit_quiet(locations, job).ok();
}

/// An accounts answer: the background check's own, or one the person or a switch asked for.
pub(super) fn accounts_answer(
    app: &mut App,
    request_id: u64,
    result: Result<AccountsUpdate, String>,
) -> Task<Msg> {
    if app.panel.accounts.watch_id == Some(request_id) {
        app.panel.accounts.watch_id = None;
        return match result {
            Ok(update) => {
                app.panel.accounts.watch_error = None;
                super::panel::accounts_read_in(app, update)
            }
            Err(error) => {
                app.panel.accounts.watch_error = Some(error);
                Task::none()
            }
        };
    }
    let switching = app
        .panel
        .accounts
        .switching
        .take_if(|switch| switch.request_id == request_id);
    let tabs = app
        .panel
        .accounts
        .restart_after_switch
        .take_if(|(id, _)| *id == request_id)
        .map(|(_, tabs)| tabs);
    let switched = result.as_ref().ok().map(|update| update.message.clone());
    let follow_up = super::panel::accounts_updated(app, result);
    if let (Some(_), Some(tabs)) = (&switched, tabs) {
        restart_account_tabs(app, tabs);
    }
    if let Some(switch) = switching {
        match switched {
            Some(message) => app.panel.accounts.notice = Some(notice(switch, message)),
            None => {
                if let Some(decision) = switch.auto {
                    app.account_suggestion = Some(decision);
                }
            }
        }
    }
    follow_up
}

fn notice(switch: PendingSwitch, message: Option<String>) -> AccountNotice {
    if let Some(decision) = switch.auto {
        return AccountNotice {
            text: format!("{} Dawsha switched to it.", decision.message),
            undo: switch.from.map(|from| (from, false)),
        };
    }
    let mut text = message.unwrap_or_else(|| format!("Switched to {}.", switch.name));
    match switch.tabs {
        0 => {}
        1 => text.push_str(" The Claude tab was resumed."),
        _ => text.push_str(" Claude tabs were resumed."),
    }
    AccountNotice {
        text,
        undo: switch.from.map(|from| (from, switch.restart)),
    }
}

/// Acts once on an account that reached its limit: switches when it may, otherwise suggests.
pub(super) fn account_suggestion(app: &mut App, report: &AccountsReport) {
    // A change that is still running decides first; the next check looks again.
    if !report.available || report.pending_add.is_some() || app.panel.accounts.busy {
        return;
    }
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
    if !app.suggestion_gate.admit(&decision) {
        return;
    }
    if dawsha_accounts::switches_automatically(&settings, &decision) {
        let name = report
            .accounts
            .iter()
            .find(|account| account.id == decision.to_id)
            .map_or_else(
                || decision.to_id.clone(),
                crate::accounts_view::account_name,
            );
        let confirm = Confirm {
            op: AccountOp::Switch(decision.to_id.clone()),
            label: name,
        };
        let restart = settings.open_tabs == OpenTabs::Restart;
        let from = Some(decision.from_id.clone());
        if start_change(app, confirm, restart, from, Some(decision.clone())) {
            return;
        }
    }
    app.account_suggestion = Some(decision);
}

/// Queues the confirmed change. A switch is remembered, so its answer can restart tabs and offer Undo.
pub(super) fn finish_account_change(app: &mut App, confirm: Confirm, restart: bool) -> bool {
    let from = app
        .panel
        .accounts
        .view
        .as_ref()
        .and_then(|view| view.rows.iter().find(|row| row.active))
        .map(|row| row.id.clone());
    start_change(app, confirm, restart, from, None)
}

fn start_change(
    app: &mut App,
    confirm: Confirm,
    restart: bool,
    from: Option<String>,
    auto: Option<RotationDecision>,
) -> bool {
    let switching = matches!(confirm.op, AccountOp::Switch(_));
    let tabs = if restart && switching {
        running_claude_tabs(app)
    } else {
        Vec::new()
    };
    let Some(request_id) = accounts_act(app, confirm.op) else {
        return false;
    };
    if switching {
        super::carry_on::account_switched(app);
        app.panel.accounts.notice = None;
        app.panel.accounts.switching = Some(PendingSwitch {
            request_id,
            from,
            name: confirm.label,
            restart,
            tabs: tabs.len(),
            auto,
        });
    }
    if !tabs.is_empty() {
        app.panel.accounts.restart_after_switch = Some((request_id, tabs));
    }
    true
}

/// Goes back to the account in use before the last switch, treating open tabs the same way.
pub(super) fn undo_switch(app: &mut App) {
    if app.panel.accounts.busy {
        return;
    }
    let Some((id, restart)) = app
        .panel
        .accounts
        .notice
        .as_ref()
        .and_then(|notice| notice.undo.clone())
    else {
        return;
    };
    let name = app
        .panel
        .accounts
        .view
        .as_ref()
        .and_then(|view| view.rows.iter().find(|row| row.id == id))
        .map_or_else(|| id.clone(), |row| row.name.clone());
    let confirm = Confirm {
        op: AccountOp::Switch(id),
        label: name,
    };
    finish_account_change(app, confirm, restart);
}
