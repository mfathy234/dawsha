//! Window state and messages for connected GitHub and Azure DevOps accounts.

use crate::delivery_load::DevopsSnapshot;
use dawsha_devops::model::AccountStatus;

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
    pub token_draft: String,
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
    TokenChanged(String),
    SaveToken,
    TokenSaved {
        request: u64,
        result: Result<AccountStatus, String>,
    },
    CancelToken,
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

/// The account row copy shown by the settings view.
pub fn account_line(account: &AccountStatus) -> String {
    let state = if account.invalid_token {
        "Saved token is invalid"
    } else {
        match account.state {
            dawsha_devops::model::AccountState::Connected => "Connected",
            dawsha_devops::model::AccountState::SignedOut => "Signed out",
            dawsha_devops::model::AccountState::CliMissing => "CLI not installed",
            dawsha_devops::model::AccountState::MissingPermission => "Missing permission",
            dawsha_devops::model::AccountState::Unavailable => "Unavailable",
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
                    state.error = None;
                }
                Err(error) => state.error = Some(error),
            }
        }
        ConnectedAccountsMsg::UseToken(account) => {
            state.token_account = Some(account);
            state.token_draft.clear();
        }
        ConnectedAccountsMsg::TokenChanged(value) => state.token_draft = value,
        ConnectedAccountsMsg::CancelToken => {
            state.token_account = None;
            state.token_draft.clear();
        }
        ConnectedAccountsMsg::AskRemove(account) => state.remove_account = Some(account),
        ConnectedAccountsMsg::CancelRemove => state.remove_account = None,
        ConnectedAccountsMsg::TokenSaved { request, result }
        | ConnectedAccountsMsg::TokenRemoved { request, result } => {
            if request != state.request || current_request != request {
                return false;
            }
            state.busy = false;
            state.token_draft.clear();
            state.token_account = None;
            state.remove_account = None;
            match result {
                Ok(account) => {
                    if let Some(snapshot) = state.snapshot.as_mut() {
                        if let Some(row) = snapshot.accounts.iter_mut().find(|row| {
                            row.provider == account.provider
                                && row.host == account.host
                                && row.org == account.org
                        }) {
                            *row = account;
                        }
                    }
                    state.error = None;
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
