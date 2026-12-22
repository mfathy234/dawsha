//! Window state and messages for connected GitHub and Azure DevOps accounts.

use crate::delivery_load::DevopsSnapshot;
use dawsha_devops::model::{AccountState, AccountStatus, ProviderKind};

/// A token the person typed. It never prints, and its memory is overwritten when it is cleared or dropped.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// The text, for the input box and the one call that checks and saves it.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Overwrites and forgets the text.
    pub fn clear(&mut self) {
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        bytes.fill(0);
        std::hint::black_box(&bytes);
    }

    /// Whether nothing is typed.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<String> for Secret {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.clear();
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

/// State for the Connected accounts section of Settings.
#[derive(Default)]
pub struct ConnectedAccountsState {
    /// Last provider and project snapshot.
    pub snapshot: Option<DevopsSnapshot>,
    /// Whether a provider operation is running.
    pub busy: bool,
    /// Last read or action failure.
    pub error: Option<String>,
    /// The account whose secret token form is open.
    pub token_account: Option<AccountStatus>,
    /// Transient token text, cleared after save or cancel.
    pub token_draft: Secret,
    /// The account whose other actions are listed.
    pub menu_for: Option<AccountStatus>,
    /// When the accounts were last checked, as a clock time.
    pub checked_at: Option<String>,
    /// Account waiting for token removal confirmation.
    pub remove_account: Option<AccountStatus>,
    /// Monotonic number used to ignore late provider results.
    pub request: u64,
}

/// Messages for account status, token management and project visibility.
#[derive(Clone)]
pub enum ConnectedAccountsMsg {
    Refresh,
    Loaded {
        request: u64,
        result: Result<DevopsSnapshot, String>,
    },
    UseToken(AccountStatus),
    TokenChanged(Secret),
    SaveToken,
    TokenSaved {
        request: u64,
        result: Result<AccountStatus, String>,
    },
    CancelToken,
    /// Open or close the other actions of an account.
    ToggleMenu(AccountStatus),
    AskRemove(AccountStatus),
    CancelRemove,
    ConfirmRemove,
    TokenRemoved {
        request: u64,
        result: Result<AccountStatus, String>,
    },
    CopyCommand(String),
    ShowProject {
        id: String,
        show: bool,
    },
}

impl std::fmt::Debug for ConnectedAccountsMsg {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            Self::Refresh => "Refresh",
            Self::Loaded { .. } => "Loaded",
            Self::UseToken(_) => "UseToken",
            Self::TokenChanged(_) => "TokenChanged([redacted])",
            Self::SaveToken => "SaveToken",
            Self::TokenSaved { .. } => "TokenSaved",
            Self::CancelToken => "CancelToken",
            Self::ToggleMenu(_) => "ToggleMenu",
            Self::AskRemove(_) => "AskRemove",
            Self::CancelRemove => "CancelRemove",
            Self::ConfirmRemove => "ConfirmRemove",
            Self::TokenRemoved { .. } => "TokenRemoved",
            Self::CopyCommand(_) => "CopyCommand",
            Self::ShowProject { .. } => "ShowProject",
        };
        formatter.write_str(label)
    }
}

fn replace_account(state: &mut ConnectedAccountsState, account: AccountStatus) {
    if let Some(snapshot) = state.snapshot.as_mut() {
        if let Some(row) = snapshot.accounts.iter_mut().find(|row| {
            row.provider == account.provider && row.host == account.host && row.org == account.org
        }) {
            *row = account;
        }
    }
}

fn clock_now() -> String {
    chrono::Local::now().format("%-I:%M %p").to_string()
}

/// One thing that can be done to an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountAction {
    CopyCommand,
    UseToken,
    RemoveToken,
}

impl AccountAction {
    /// The button's words.
    pub fn label(self) -> &'static str {
        match self {
            Self::CopyCommand => "Copy command",
            Self::UseToken => "Use a token instead",
            Self::RemoveToken => "Remove saved token",
        }
    }
}

/// The one button an account shows for its state, and what its menu holds. A working saved token offers no other token.
pub fn account_actions(account: &AccountStatus) -> (Option<AccountAction>, Vec<AccountAction>) {
    let connected = account.state == AccountState::Connected && !account.invalid_token;
    let token_allowed = (account.provider == ProviderKind::Github || account.org.is_some())
        && !(connected && account.has_token);
    let main = if account.invalid_token && token_allowed {
        Some(AccountAction::UseToken)
    } else if account.command.is_some() {
        Some(AccountAction::CopyCommand)
    } else if !connected && token_allowed {
        Some(AccountAction::UseToken)
    } else {
        None
    };
    let mut more = Vec::new();
    if token_allowed && main != Some(AccountAction::UseToken) {
        more.push(AccountAction::UseToken);
    }
    if account.has_token {
        more.push(AccountAction::RemoveToken);
    }
    (main, more)
}

/// The account row copy shown by the settings view.
pub fn account_line(account: &AccountStatus) -> String {
    let state = if account.invalid_token {
        "Saved token is invalid"
    } else {
        match account.state {
            AccountState::Connected => "Connected",
            AccountState::SignedOut => "Signed out",
            AccountState::CliMissing => "CLI not installed",
            AccountState::MissingPermission => "Missing permission",
            AccountState::Unavailable => "Unavailable",
        }
    };
    let name = account
        .account
        .as_deref()
        .unwrap_or("Account name unavailable");
    let via = match account.via {
        Some(dawsha_devops::model::Via::Token) => " using saved token",
        Some(dawsha_devops::model::Via::Cli) => " using CLI sign-in",
        None => "",
    };
    format!("{state}: {name}{via}")
}

/// A stable account name used in the remove confirmation.
pub fn account_name(account: &AccountStatus) -> String {
    account.org.as_ref().map_or_else(
        || account.host.clone(),
        |org| format!("{} / {org}", account.host),
    )
}

/// Applies account and project messages, returning whether the window state changed.
pub fn apply(
    state: &mut ConnectedAccountsState,
    current_request: u64,
    message: ConnectedAccountsMsg,
) -> bool {
    match message {
        ConnectedAccountsMsg::Refresh => {
            state.request = state.request.saturating_add(1);
            state.busy = true;
            state.error = None;
        }
        ConnectedAccountsMsg::Loaded { request, result } => {
            if request != state.request || current_request != request {
                return false;
            }
            state.busy = false;
            match result {
                Ok(snapshot) => {
                    state.snapshot = Some(snapshot);
                    state.checked_at = Some(clock_now());
                    state.error = None;
                }
                Err(error) => state.error = Some(error),
            }
        }
        ConnectedAccountsMsg::UseToken(account) => {
            state.token_account = Some(account);
            state.token_draft.clear();
            state.menu_for = None;
            state.error = None;
        }
        ConnectedAccountsMsg::TokenChanged(value) => state.token_draft = value,
        ConnectedAccountsMsg::CancelToken => {
            state.token_account = None;
            state.token_draft.clear();
        }
        ConnectedAccountsMsg::ToggleMenu(account) => {
            let open = state.menu_for.as_ref() == Some(&account);
            state.menu_for = (!open).then_some(account);
        }
        ConnectedAccountsMsg::AskRemove(account) => {
            state.remove_account = Some(account);
            state.menu_for = None;
        }
        ConnectedAccountsMsg::CancelRemove => state.remove_account = None,
        ConnectedAccountsMsg::TokenSaved { request, result } => {
            if request != state.request || current_request != request {
                return false;
            }
            state.busy = false;
            match result {
                Ok(account) if account.state == AccountState::Connected => {
                    state.token_draft.clear();
                    state.token_account = None;
                    state.error = None;
                    state.checked_at = Some(clock_now());
                    replace_account(state, account);
                }
                Ok(account) => state.error = Some(account_line(&account)),
                Err(error) => state.error = Some(error),
            }
        }
        ConnectedAccountsMsg::TokenRemoved { request, result } => {
            if request != state.request || current_request != request {
                return false;
            }
            state.busy = false;
            state.remove_account = None;
            match result {
                Ok(account) => {
                    state.error = None;
                    replace_account(state, account);
                }
                Err(error) => state.error = Some(error),
            }
        }
        ConnectedAccountsMsg::CopyCommand(_) => return false,
        ConnectedAccountsMsg::SaveToken
        | ConnectedAccountsMsg::ConfirmRemove
        | ConnectedAccountsMsg::ShowProject { .. } => return false,
    }
    true
}
