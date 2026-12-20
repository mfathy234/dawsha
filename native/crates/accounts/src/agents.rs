//! Which account each coding agent is signed in with, read from the files the agents keep. Plans come from the same fields.

use crate::cipher::decode_base64;
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// How long a discovered account set is reused before the files are read again.
pub const AGENT_ACCOUNTS_CACHE_MS: i64 = 60_000;

/// What kind of account an agent is signed in with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountKind {
    /// A signed-in account with an email.
    Account,
    /// An API key, with no email.
    ApiKey,
    /// Nothing found.
    None,
}

/// One agent's account as Dawsha shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentAccount {
    /// Email, when the agent reports one.
    pub email: Option<String>,
    /// Plan label, when recognised.
    pub plan: Option<String>,
    /// Kind of account.
    pub kind: AccountKind,
}

/// The accounts of every agent Dawsha reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentAccounts {
    /// Claude Code's account.
    pub claude: AgentAccount,
    /// Codex's account.
    pub codex: AgentAccount,
    /// Antigravity's account.
    pub agy: AgentAccount,
}

/// The account of an agent that is not signed in.
pub const NO_ACCOUNT: AgentAccount = AgentAccount {
    email: None,
    plan: None,
    kind: AccountKind::None,
};

fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
}

/// Maps a plan name or tier to a label Dawsha shows; unknown names give None.
pub fn plan_name(value: Option<&Value>) -> Option<String> {
    let raw = text(value)?.to_lowercase();
    let name = if raw.contains("enterprise") {
        "Enterprise"
    } else if raw.contains("team") {
        "Team"
    } else if raw.contains("max") {
        "Max"
    } else if raw
        .split(|character: char| !character.is_ascii_lowercase())
        .any(|word| word == "pro")
    {
        "Pro"
    } else if raw.contains("plus") {
        "Plus"
    } else if raw.contains("free") {
        "Free"
    } else {
        return None;
    };
    Some(name.to_string())
}

/// Reads a JWT's payload without verifying it. Malformed tokens give None.
pub fn decode_jwt_payload(token: Option<&Value>) -> Option<Map<String, Value>> {
    let token = token?.as_str()?;
    let parts: Vec<&str> = token.split('.').collect();
    let payload = parts.get(1).copied()?;
    if parts.len() < 2
        || payload.is_empty()
        || !payload
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return None;
    }
    let standard = payload.replace('-', "+").replace('_', "/");
    let bytes = decode_base64(&standard).ok()?;
    let parsed: Value = serde_json::from_slice(&bytes).ok()?;
    parsed.as_object().cloned()
}

const SEAT_PLANS: [&str; 2] = ["Team", "Enterprise"];

/// The plan of the signed-in Claude account: a team or enterprise organization wins, then the subscription, then the rate-limit tier.
pub fn claude_plan(oauth: &Map<String, Value>) -> Option<String> {
    let seat = plan_name(oauth.get("organizationType"));
    if let Some(seat) = seat.filter(|name| SEAT_PLANS.contains(&name.as_str())) {
        return Some(seat);
    }
    ["subscriptionType", "userRateLimitTier", "organizationType"]
        .iter()
        .find_map(|key| plan_name(oauth.get(*key)))
}

/// Claude's account from its config object's `oauthAccount` block.
pub fn claude_account(config: &Value) -> AgentAccount {
    let Some(oauth) = config.get("oauthAccount").and_then(Value::as_object) else {
        return NO_ACCOUNT;
    };
    match text(oauth.get("emailAddress")) {
        Some(email) => AgentAccount {
            email: Some(email),
            plan: claude_plan(oauth),
            kind: AccountKind::Account,
        },
        None => NO_ACCOUNT,
    }
}

/// Antigravity's account: `google_accounts.json` names the signed-in Google account as `active`.
pub fn agy_account(accounts: &Value) -> AgentAccount {
    match text(accounts.get("active")) {
        Some(email) => AgentAccount {
            email: Some(email),
            plan: None,
            kind: AccountKind::Account,
        },
        None => NO_ACCOUNT,
    }
}

/// Codex's account from its `auth.json`: the id token's email and plan claim, or API-key mode.
pub fn codex_account(auth: &Value) -> AgentAccount {
    let claims = decode_jwt_payload(auth.get("tokens").and_then(|tokens| tokens.get("id_token")));
    if let Some(claims) = claims.as_ref() {
        if let Some(email) = text(claims.get("email")) {
            let plan = claims
                .get("https://api.openai.com/auth")
                .and_then(|auth| plan_name(auth.get("chatgpt_plan_type")));
            return AgentAccount {
                email: Some(email),
                plan,
                kind: AccountKind::Account,
            };
        }
    }
    let mode: String = auth
        .get("auth_mode")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase()
        .chars()
        .filter(char::is_ascii_lowercase)
        .collect();
    if mode == "apikey" || text(auth.get("OPENAI_API_KEY")).is_some() {
        AgentAccount {
            email: None,
            plan: None,
            kind: AccountKind::ApiKey,
        }
    } else {
        NO_ACCOUNT
    }
}

/// The Claude config files that may name the signed-in account, in the order Dawsha checks them.
/// `DAWSHA_CLAUDE_HOME` replaces `CLAUDE_CONFIG_DIR` here, exactly as in the Electron app.
pub fn claude_config_paths(
    home: &Path,
    dawsha_claude_home: Option<&Path>,
    claude_config_dir: Option<&Path>,
) -> Vec<PathBuf> {
    let claude_home = dawsha_claude_home
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(".claude"));
    let config_dir = if dawsha_claude_home.is_some() {
        None
    } else {
        claude_config_dir
    };
    let mut paths: Vec<PathBuf> = config_dir
        .map(|dir| dir.join(".claude.json"))
        .into_iter()
        .collect();
    if let Some(parent) = claude_home.parent() {
        paths.push(parent.join(".claude.json"));
    }
    paths.push(claude_home.join(".claude.json"));
    paths
}

/// The first Claude config that names an account wins; none gives [`NO_ACCOUNT`].
pub fn read_claude_account(paths: &[PathBuf]) -> AgentAccount {
    paths
        .iter()
        .map(|path| claude_account(&read_json(path).unwrap_or(Value::Null)))
        .find(|account| account.kind != AccountKind::None)
        .unwrap_or(NO_ACCOUNT)
}

/// Reads every agent's account from the files at the given paths. A missing or unreadable file gives no account for that agent.
pub fn read_agent_accounts(
    claude_paths: &[PathBuf],
    codex_auth: Option<&Path>,
    agy_accounts: Option<&Path>,
) -> AgentAccounts {
    AgentAccounts {
        claude: read_claude_account(claude_paths),
        codex: codex_auth
            .and_then(read_json)
            .map_or(NO_ACCOUNT, |auth| codex_account(&auth)),
        agy: agy_accounts
            .and_then(read_json)
            .map_or(NO_ACCOUNT, |accounts| agy_account(&accounts)),
    }
}

fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Remembers the last discovered accounts for [`AGENT_ACCOUNTS_CACHE_MS`], unless a fresh read is asked for.
#[derive(Default)]
pub struct AgentAccountsCache {
    cached: Option<(i64, AgentAccounts)>,
}

impl AgentAccountsCache {
    /// Returns the cached accounts, or reads them again when they are stale or `fresh` is set.
    pub fn get(
        &mut self,
        fresh: bool,
        now: i64,
        read: impl FnOnce() -> AgentAccounts,
    ) -> AgentAccounts {
        if !fresh {
            if let Some((at, value)) = &self.cached {
                if now - at < AGENT_ACCOUNTS_CACHE_MS {
                    return value.clone();
                }
            }
        }
        let value = read();
        self.cached = Some((now, value.clone()));
        value
    }
}
