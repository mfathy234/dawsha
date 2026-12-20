//! The right side panel: whether it is open, which tab shows, and what each tab has loaded. The window's messages that
//! change it are handled in `app::panel`; the drawing is in `view::panel`.

use crate::accounts_view::AccountsView;
use crate::services::AccountOp;
use crate::usage_view::UsageView;
use std::time::{Duration, Instant};

/// How long the Usage tab waits before it reads the usage again while it is open (the Electron Usage view refreshes every 30 s).
pub const USAGE_REFRESH: Duration = Duration::from_secs(30);

/// The panel's two tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PanelTab {
    /// The saved Claude accounts.
    #[default]
    Accounts,
    /// Today's and this week's usage.
    Usage,
}

/// Everything the side panel remembers.
#[derive(Debug, Default)]
pub struct Panel {
    /// Whether the panel is shown.
    pub open: bool,
    /// The tab that is shown.
    pub tab: PanelTab,
    /// The Usage tab's data.
    pub usage: UsageState,
    /// The Accounts tab's data.
    pub accounts: AccountsState,
}

/// What the Usage tab has loaded.
#[derive(Debug, Default)]
pub struct UsageState {
    /// The last usage that loaded.
    pub view: Option<UsageView>,
    /// Why the last read failed, when it did.
    pub error: Option<String>,
    /// True while a read is running.
    pub loading: bool,
    /// When the last read finished.
    pub loaded_at: Option<Instant>,
}

/// What the Accounts tab has loaded.
#[derive(Debug, Default)]
pub struct AccountsState {
    /// The accounts as they were last read.
    pub view: Option<AccountsView>,
    /// Why the last action or read failed, when it did.
    pub error: Option<String>,
    /// A sentence about the last action, such as what it switched to.
    pub message: Option<String>,
    /// True while an action or a read is running.
    pub busy: bool,
    /// The change waiting for the user's confirmation.
    pub confirm: Option<Confirm>,
}

/// A switch or removal waiting for the user to confirm it, with the account's name for the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    /// The change to make on confirm.
    pub op: AccountOp,
    /// The account's name, shown in the dialog's message and on its button.
    pub label: String,
}

impl Panel {
    /// True when the Usage tab is open and its last read is older than [`USAGE_REFRESH`] (or it has never been read).
    pub fn usage_due(&self, now: Instant) -> bool {
        self.open
            && self.tab == PanelTab::Usage
            && !self.usage.loading
            && self
                .usage
                .loaded_at
                .is_none_or(|at| now.duration_since(at) >= USAGE_REFRESH)
    }
}
