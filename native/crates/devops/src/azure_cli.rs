//! Azure CLI sign-in: reads an access token through az, caches it until shortly before it expires, and decodes identity claims.

use crate::azure_types::Identity;
use crate::provider::DevopsError;
use crate::transport::{CliCall, CliRunner};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// The az arguments that print an Azure DevOps access token.
pub const TOKEN_ARGS: [&str; 8] = [
    "account",
    "get-access-token",
    "--resource",
    "499b84ac-1321-427f-aa17-267ca6975798",
    "--query",
    "accessToken",
    "-o",
    "tsv",
];

const TOKEN_TIMEOUT_MS: u64 = 30_000;
const REFRESH_MARGIN_MS: u64 = 60_000;
const DEFAULT_LIFETIME_MS: u64 = 5 * 60_000;
const FAILURE_KEPT_MS: u64 = 5_000;

/// The access token for az sign-in, shared by every Azure provider that uses it, with the identities and repository
/// ids already read. Clones share one cache.
#[derive(Clone, Default)]
pub struct AzureCredentials {
    token: Arc<Mutex<Cached>>,
    identities: Arc<Mutex<HashMap<(String, u64), Identity>>>,
    repositories: Arc<Mutex<HashMap<String, String>>>,
}

#[derive(Default)]
struct Cached {
    token: Option<(String, u64)>,
    failed: Option<(DevopsError, u64)>,
}

impl std::fmt::Debug for AzureCredentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("AzureCredentials")
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn identity_key(org: &str, saved: Option<&str>) -> (String, u64) {
    let mut hasher = DefaultHasher::new();
    saved.hash(&mut hasher);
    (org.to_lowercase(), hasher.finish())
}

impl AzureCredentials {
    /// An empty cache; the first `get` runs az.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets everything cached so the next request asks again.
    pub fn invalidate(&self) {
        *locked(&self.token) = Cached::default();
        locked(&self.identities).clear();
        locked(&self.repositories).clear();
    }

    /// A usable token, from the cache when it is still fresh, else from az. Callers that arrive together wait for
    /// one az run.
    pub fn get(&self, runner: &dyn CliRunner) -> Result<String, DevopsError> {
        let mut cached = locked(&self.token);
        if let Some((token, expires)) = cached.token.as_ref() {
            if *expires > now_ms() + REFRESH_MARGIN_MS {
                return Ok(token.clone());
            }
        }
        if let Some((error, until)) = cached.failed.as_ref() {
            if *until > now_ms() {
                return Err(error.clone());
            }
        }
        match fetch_token(runner) {
            Ok(token) => {
                let expires =
                    token_expiry(&token).unwrap_or_else(|| now_ms() + DEFAULT_LIFETIME_MS);
                cached.token = Some((token.clone(), expires));
                Ok(token)
            }
            Err(error) => {
                cached.failed = Some((error.clone(), now_ms() + FAILURE_KEPT_MS));
                Err(error)
            }
        }
    }

    pub(crate) fn identity(&self, org: &str, saved: Option<&str>) -> Option<Identity> {
        locked(&self.identities)
            .get(&identity_key(org, saved))
            .cloned()
    }

    pub(crate) fn keep_identity(&self, org: &str, saved: Option<&str>, identity: &Identity) {
        locked(&self.identities).insert(identity_key(org, saved), identity.clone());
    }

    pub(crate) fn repository(&self, key: &str) -> Option<String> {
        locked(&self.repositories).get(key).cloned()
    }

    pub(crate) fn keep_repository(&self, key: String, id: &str) {
        locked(&self.repositories).insert(key, id.to_owned());
    }
}

fn fetch_token(runner: &dyn CliRunner) -> Result<String, DevopsError> {
    let args: Vec<String> = TOKEN_ARGS.iter().map(|arg| (*arg).to_owned()).collect();
    let reply = runner.run(&CliCall {
        cwd: "",
        program: "az",
        args: &args,
        env: &[],
        stdin: None,
        timeout_ms: TOKEN_TIMEOUT_MS,
    });
    if reply.missing {
        return Err(DevopsError::new(
            crate::model::AccountState::CliMissing,
            "Install the Azure CLI to connect.",
        ));
    }
    let token = reply.stdout.trim().to_owned();
    if !reply.ok || token.is_empty() {
        return Err(DevopsError::new(
            crate::model::AccountState::SignedOut,
            "Sign in to Azure DevOps and check again.",
        ));
    }
    Ok(token)
}

/// The expiry time in milliseconds since the epoch, read from a JWT's `exp` claim. Opaque tokens have none.
pub fn token_expiry(token: &str) -> Option<u64> {
    let claims = jwt_claims(token)?;
    let seconds = claims.get("exp")?.as_u64()?;
    seconds.checked_mul(1000)
}

/// The identity claims of a JWT access token, or None when it is opaque or unreadable.
pub fn jwt_claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// The account name az shows for a token: the first readable identity claim.
pub fn account_from_token(token: &str) -> Option<String> {
    let claims = jwt_claims(token)?;
    ["preferred_username", "upn", "name"]
        .iter()
        .find_map(|key| claims.get(*key).and_then(Value::as_str).map(str::to_owned))
}

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}
