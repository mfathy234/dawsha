//! What the Accounts tab shows, built from the accounts report: the saved Claude accounts, the one in use, and their limits.
//! The organization id and the saved logins never reach this view.

use crate::agent_accounts::AgentAccounts;
use crate::format::reset_text;
use dawsha_accounts::{Account, AccountsReport, LimitWindow};

/// The Claude windows the Electron app names, by their key.
const WINDOW_NAMES: [(&str, &str); 2] = [("five_hour", "5-hour"), ("seven_day", "Weekly")];

/// One thin limit bar: a window's name, how much of it is used, and when it resets.
#[derive(Clone, Debug, PartialEq)]
pub struct LimitBar {
    /// The window's name, such as "5-hour".
    pub label: String,
    /// Used share, 0 to 100.
    pub percent: f64,
    /// The reset sentence, such as "Resets in 2h 15m".
    pub reset: String,
    /// When the window resets, in Unix milliseconds, when the provider says.
    pub resets_at: Option<i64>,
}

/// One saved account as the tab lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct AccountRow {
    /// The account's id, used to switch or remove it.
    pub id: String,
    /// The name shown: the label, or the email when there is no label.
    pub name: String,
    /// The saved label before the email fallback is applied.
    pub label: String,
    /// The login email.
    pub email: String,
    /// The colour name from the vault (blue, violet, ...).
    pub color: String,
    /// True for the account Claude Code is signed in with.
    pub active: bool,
    /// False when the account is switched off in Dawsha.
    pub enabled: bool,
    /// True when the saved login stopped working and needs a new sign-in.
    pub needs_login: bool,
    /// The account's limits, when they are known.
    pub limits: Vec<LimitBar>,
}

/// The Accounts tab's content.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AccountsView {
    /// False when accounts cannot be stored on this computer.
    pub available: bool,
    /// The sentence explaining why accounts are unavailable.
    pub reason: Option<String>,
    /// Saved accounts in display order.
    pub rows: Vec<AccountRow>,
    /// The email Claude Code is signed in with, when it is signed in.
    pub live_email: Option<String>,
    /// True when the login Claude Code uses is one of the saved accounts.
    pub live_saved: bool,
    /// True while the person is signing in to add or renew an account.
    pub pending_add: bool,
    /// Current identities for Claude, Codex, and Antigravity.
    pub agent_accounts: AgentAccounts,
}

impl AccountsView {
    /// The view for a report at `now` (Unix milliseconds).
    pub fn build(report: &AccountsReport, now: i64) -> Self {
        Self {
            available: report.available,
            reason: report.reason.clone(),
            rows: report
                .accounts
                .iter()
                .map(|account| row(account, report.active_id.as_deref(), now))
                .collect(),
            live_email: report.live.as_ref().map(|identity| identity.email.clone()),
            live_saved: report.active_id.is_some(),
            pending_add: report.pending_add.is_some(),
            agent_accounts: AgentAccounts::default(),
        }
    }
}

/// The name an account is listed under: its label, or its email when the label is blank.
pub fn account_name(account: &Account) -> String {
    let label = account.label.trim();
    if label.is_empty() {
        account.email.clone()
    } else {
        label.to_string()
    }
}

fn row(account: &Account, active_id: Option<&str>, now: i64) -> AccountRow {
    AccountRow {
        id: account.id.clone(),
        name: account_name(account),
        label: account.label.clone(),
        email: account.email.clone(),
        color: account.color.clone(),
        active: active_id == Some(account.id.as_str()),
        enabled: account.enabled,
        needs_login: account.needs_login,
        limits: account
            .limits
            .as_ref()
            .map(|entry| {
                entry
                    .windows
                    .iter()
                    .map(|window| limit_bar(window, now))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// One window as a bar, its reset sentence read at `now` (Unix milliseconds).
pub fn limit_bar(window: &LimitWindow, now: i64) -> LimitBar {
    let label = WINDOW_NAMES
        .iter()
        .find(|(key, _)| *key == window.key)
        .map_or_else(|| window.label.clone(), |(_, name)| (*name).to_string());
    LimitBar {
        label,
        percent: window.percent.clamp(0.0, 100.0),
        reset: reset_text(window.resets_at, now),
        resets_at: window.resets_at,
    }
}
