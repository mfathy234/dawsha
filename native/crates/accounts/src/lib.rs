//! Saved agent accounts: the vault, the live Claude login, limit parsing and warnings, switch suggestions, and agent account discovery.

pub mod agents;
pub mod cipher;
pub mod claude_config;
pub mod homes;
#[cfg(target_os = "macos")]
mod keychain;
pub mod login;
pub mod rotation;
pub mod service;
pub mod usage;
pub mod vault;
pub mod warnings;

mod add;
mod refresh;
mod shared_login;

pub use agents::{
    agy_account, claude_account, claude_config_paths, claude_plan, codex_account,
    decode_jwt_payload, plan_name, read_agent_accounts, AccountKind, AgentAccount, AgentAccounts,
    AgentAccountsCache, NO_ACCOUNT,
};
#[cfg(windows)]
pub use cipher::LocalStateCipher;
pub use cipher::{local_state_path, Cipher};
pub use login::{
    folder_store, identity_of, live_store, login_paths, read_credentials, read_oauth_account,
    write_credentials, write_oauth_account, write_oauth_account_observing, CredentialStore,
    FileCredentialStore, Identity, LoginPaths,
};
pub use rotation::{
    decide_rotation, default_account_settings, pick_next_account, sanitize_account_settings,
    switches_automatically, used_percent, AccountSettings, NearLimit, OpenTabs, PickBy,
    RotationAction, RotationDecision, SuggestionGate, WindowChoice,
};
pub use service::{
    AccountPatch, AccountsReport, AccountsService, AccountsServiceDeps, Changed, StatusReading,
    ADD_TIMEOUT_MS, GUARD_MS, LIMITS_FETCH_MIN_MS, LIMITS_FETCH_MS,
};
pub use shared_login::sign_in_home;
pub use usage::{
    access_expired, api_base_from_env, fetch_usage, oauth_fields, parse_usage, refresh_credentials,
    HttpMethod, HttpReply, HttpRequest, HttpSend, LimitEntry, LimitWindow, OauthFields,
    RefreshOutcome, UsageOutcome,
};
pub use vault::{
    account_id, clean_label, validate_id, Account, AccountVault, PendingAdd, SavedLogin,
    ACCOUNT_COLORS, MAX_ACCOUNTS, MAX_LABEL,
};
pub use warnings::{
    detect_warnings, migrate_limit_warnings, sanitize_warned_windows, WarnedWindow,
};
