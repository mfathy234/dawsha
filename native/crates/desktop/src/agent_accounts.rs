//! Read-only signed-in identity summaries for Claude, Codex, and Antigravity.

use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// The way an agent is signed in, without exposing any credential value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountKind {
    /// The config contains a signed-in account identity.
    Account,
    /// Codex is configured with an API key.
    ApiKey,
    /// No supported sign-in was found.
    #[default]
    None,
}

/// The non-secret identity details shown for one agent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentAccount {
    /// The signed-in email, when the provider has one.
    pub email: Option<String>,
    /// A known plan name, when the provider exposes one.
    pub plan: Option<String>,
    /// Whether this is an account, API key, or no sign-in.
    pub kind: AccountKind,
}

/// The identity summaries for the three built-in agents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentAccounts {
    /// Claude Code's identity.
    pub claude: AgentAccount,
    /// Codex's identity.
    pub codex: AgentAccount,
    /// Antigravity's identity.
    pub agy: AgentAccount,
}

/// Explicit config paths used to read identities without consulting other folders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentAccountPaths {
    /// Claude's config file containing `oauthAccount`.
    pub claude_config: Option<PathBuf>,
    /// Codex's `auth.json` file.
    pub codex_auth: Option<PathBuf>,
    /// Antigravity's `google_accounts.json` file.
    pub agy_accounts: Option<PathBuf>,
}

/// Reads provider identities from the supplied files. Missing or malformed files mean no identity.
pub fn read(paths: &AgentAccountPaths) -> AgentAccounts {
    AgentAccounts {
        claude: paths
            .claude_config
            .as_deref()
            .map_or_else(AgentAccount::default, read_claude),
        codex: paths
            .codex_auth
            .as_deref()
            .map_or_else(AgentAccount::default, read_codex),
        agy: paths
            .agy_accounts
            .as_deref()
            .map_or_else(AgentAccount::default, read_agy),
    }
}

fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn read_claude(path: &Path) -> AgentAccount {
    let config = read_json(path);
    let Some(oauth) = config
        .as_ref()
        .and_then(|value| value.get("oauthAccount"))
        .and_then(Value::as_object)
    else {
        return AgentAccount::default();
    };
    let Some(email) = text(oauth.get("emailAddress")) else {
        return AgentAccount::default();
    };
    let org = text(oauth.get("organizationType"));
    let plan = org
        .as_deref()
        .and_then(plan_name)
        .filter(|name| matches!(name.as_str(), "Team" | "Enterprise"))
        .or_else(|| {
            ["subscriptionType", "userRateLimitTier", "organizationType"]
                .iter()
                .filter_map(|key| text(oauth.get(*key)).as_deref().and_then(plan_name))
                .next()
        });
    AgentAccount {
        email: Some(email),
        plan,
        kind: AccountKind::Account,
    }
}

fn read_codex(path: &Path) -> AgentAccount {
    let Some(value) = read_json(path) else {
        return AgentAccount::default();
    };
    let record = value.as_object();
    let claims = record
        .and_then(|root| root.get("tokens"))
        .and_then(Value::as_object)
        .and_then(|tokens| tokens.get("id_token"))
        .and_then(Value::as_str)
        .and_then(jwt_payload);
    let email = claims
        .as_ref()
        .and_then(|payload| text(payload.get("email")));
    if let (Some(claims), Some(email)) = (claims.as_ref(), email) {
        let auth = claims
            .get("https://api.openai.com/auth")
            .and_then(Value::as_object);
        return AgentAccount {
            email: Some(email),
            plan: auth
                .and_then(|value| text(value.get("chatgpt_plan_type")))
                .as_deref()
                .and_then(plan_name),
            kind: AccountKind::Account,
        };
    }
    let is_api_key = record.is_some_and(|root| {
        let mode = text(root.get("auth_mode")).unwrap_or_default();
        mode.chars()
            .filter(char::is_ascii_alphabetic)
            .collect::<String>()
            .eq_ignore_ascii_case("apikey")
            || text(root.get("OPENAI_API_KEY")).is_some()
    });
    AgentAccount {
        kind: if is_api_key {
            AccountKind::ApiKey
        } else {
            AccountKind::None
        },
        ..AgentAccount::default()
    }
}

fn read_agy(path: &Path) -> AgentAccount {
    let email = read_json(path)
        .as_ref()
        .and_then(|value| value.get("active"))
        .and_then(|value| text(Some(value)));
    AgentAccount {
        kind: if email.is_some() {
            AccountKind::Account
        } else {
            AccountKind::None
        },
        email,
        plan: None,
    }
}

fn jwt_payload(token: &str) -> Option<Map<String, Value>> {
    let encoded = token.split('.').nth(1)?;
    let bytes = decode_base64_url(encoded)?;
    serde_json::from_slice::<Value>(&bytes)
        .ok()?
        .as_object()
        .cloned()
}

fn decode_base64_url(encoded: &str) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    let mut buffer = 0_u32;
    let mut bits = 0_u32;
    for byte in encoded.bytes() {
        let value = match byte {
            b'A'..=b'Z' => u32::from(byte - b'A'),
            b'a'..=b'z' => u32::from(byte - b'a') + 26,
            b'0'..=b'9' => u32::from(byte - b'0') + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            let byte = u8::try_from((buffer >> bits) & 255).ok()?;
            output.push(byte);
        }
    }
    Some(output)
}

fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn plan_name(value: &str) -> Option<String> {
    let value = value.to_ascii_lowercase();
    if value.contains("enterprise") {
        Some("Enterprise".to_string())
    } else if value.contains("team") {
        Some("Team".to_string())
    } else if value.contains("max") {
        Some("Max".to_string())
    } else if value.contains("pro") {
        Some("Pro".to_string())
    } else if value.contains("plus") {
        Some("Plus".to_string())
    } else if value.contains("free") {
        Some("Free".to_string())
    } else {
        None
    }
}
