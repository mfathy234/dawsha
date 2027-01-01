//! The saved-account vault: a public index plus one encrypted login file per account, in Dawsha's own data folder.

use crate::cipher::Cipher;
use crate::usage::{LimitEntry, LimitWindow};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

/// Colours an account can wear. Each maps to a `--acct-<name>` token in the stylesheet.
pub const ACCOUNT_COLORS: [&str; 7] = ["blue", "violet", "green", "amber", "rose", "teal", "slate"];
/// Most accounts Dawsha keeps.
pub const MAX_ACCOUNTS: usize = 24;
/// Longest label, in characters.
pub const MAX_LABEL: usize = 40;

/// A saved Claude login as the page sees it. The login itself never leaves the vault.
#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    /// Stable account identifier.
    pub id: String,
    /// Login email.
    pub email: String,
    /// Optional organization name.
    pub organization_name: Option<String>,
    /// Organization identifier used to derive the id; kept in the index, not shown.
    pub organization_id: Option<String>,
    /// Optional plan label.
    pub plan: Option<String>,
    /// The name the person gave it; empty means "use the email".
    pub label: String,
    /// One of [`ACCOUNT_COLORS`].
    pub color: String,
    /// Off: kept, but never picked when Dawsha suggests or makes a switch.
    pub enabled: bool,
    /// Creation time in Unix milliseconds.
    pub added_at: i64,
    /// Last switch time in Unix milliseconds.
    pub last_used_at: Option<i64>,
    /// Latest limits: fetched from Anthropic, or reported by Claude while it was active.
    pub limits: Option<LimitEntry>,
    /// Its saved login stopped working (the refresh token was refused): it needs Update login.
    pub needs_login: bool,
}

/// An account-add transaction that has not finished yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAdd {
    /// When the add started, in Unix milliseconds.
    pub started_at: i64,
    /// Set when the person is renewing the login of an account they already saved.
    pub replace_id: Option<String>,
    /// The account whose login was kept aside when the add started.
    pub previous_id: Option<String>,
}

/// One saved login: the credential text Claude Code keeps, and who it belongs to.
#[derive(Clone, PartialEq)]
pub struct SavedLogin {
    /// Opaque Claude credential JSON.
    pub credentials: String,
    /// Claude config `oauthAccount` object.
    pub oauth_account: Map<String, Value>,
}

/// Never shows what it holds: it has secrets.
impl std::fmt::Debug for SavedLogin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SavedLogin(..)")
    }
}

/// Derives the stable account id: the first 16 hex digits of SHA-256 over the lower-cased email and organization id.
pub fn account_id(email: &str, organization_id: Option<&str>) -> String {
    let digest = Sha256::digest(format!(
        "{}\n{}",
        email.to_lowercase(),
        organization_id.unwrap_or("")
    ));
    digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Accepts only the 16-character lower-case hex ids the vault writes.
pub fn validate_id(id: &str) -> Result<(), String> {
    if id.len() == 16
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        Ok(())
    } else {
        Err("The account identifier is invalid.".to_string())
    }
}

/// Safe account label: no control characters, trimmed, at most [`MAX_LABEL`] characters; None when a control character is present.
pub fn clean_label(value: &str) -> Option<String> {
    if value.chars().any(char::is_control) {
        return None;
    }
    Some(value.trim().chars().take(MAX_LABEL).collect())
}

/// Disk-backed vault using `index.json` and `<account-id>.bin` in the folder given.
pub struct AccountVault<C: Cipher> {
    dir: PathBuf,
    cipher: C,
    accounts: Vec<Account>,
    pending: Option<PendingAdd>,
    loaded: bool,
}

impl<C: Cipher> AccountVault<C> {
    /// Creates a vault rooted at the explicitly supplied Dawsha data folder.
    pub fn new(dir: &Path, cipher: C) -> Self {
        Self {
            dir: dir.to_path_buf(),
            cipher,
            accounts: Vec::new(),
            pending: None,
            loaded: false,
        }
    }

    /// The folder the saved logins are in.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Whether the keystore can encrypt saved logins.
    pub fn cipher_available(&self) -> bool {
        self.cipher.available()
    }

    /// Reads the public index; missing or malformed indexes start empty.
    pub fn load(&mut self) -> Result<(), String> {
        if self.loaded {
            return Ok(());
        }
        let parsed = fs::read_to_string(self.dir.join("index.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        if let Some(value) = parsed {
            self.accounts = sanitize_accounts(&value);
            self.pending = sanitize_pending(value.get("pendingAdd"));
        }
        self.loaded = true;
        Ok(())
    }

    /// Returns saved accounts in display order.
    pub fn accounts(&self) -> &[Account] {
        &self.accounts
    }

    /// Finds a saved account by id.
    pub fn find(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|item| item.id == id)
    }

    /// The account-add transaction marker, if one is open.
    pub fn pending_add(&self) -> Option<&PendingAdd> {
        self.pending.as_ref()
    }

    /// Saves or clears the account-add transaction marker.
    pub fn set_pending_add(&mut self, pending: Option<PendingAdd>) -> Result<(), String> {
        self.pending = pending;
        self.save_index()
    }

    /// The first colour no saved account uses, or the next one in rotation.
    pub fn next_color(&self) -> String {
        let used: Vec<&str> = self
            .accounts
            .iter()
            .map(|item| item.color.as_str())
            .collect();
        ACCOUNT_COLORS
            .iter()
            .find(|color| !used.contains(color))
            .copied()
            .unwrap_or(ACCOUNT_COLORS[self.accounts.len() % ACCOUNT_COLORS.len()])
            .to_string()
    }

    /// Adds the account or replaces its metadata and login. The login is written before the index, so the index never names a missing file.
    pub fn save(&mut self, account: Account, login: &SavedLogin) -> Result<(), String> {
        validate_id(&account.id)?;
        fs::create_dir_all(&self.dir)
            .map_err(|_| "The account folder could not be created.".to_string())?;
        let clear = json!({"credentials": login.credentials, "oauthAccount": login.oauth_account})
            .to_string();
        let encrypted = self.cipher.encrypt(clear.as_bytes())?;
        atomic_write(&self.login_path(&account.id), &encrypted)?;
        if let Some(found) = self.accounts.iter_mut().find(|item| item.id == account.id) {
            *found = account;
        } else {
            self.accounts.push(account);
        }
        self.save_index()
    }

    /// Replaces a saved account's metadata; unknown ids are ignored.
    pub fn update(&mut self, account: Account) -> Result<(), String> {
        validate_id(&account.id)?;
        if let Some(found) = self.accounts.iter_mut().find(|item| item.id == account.id) {
            *found = account;
        }
        self.save_index()
    }

    /// Reorders known accounts by the supplied identifiers, keeping omitted accounts at the end.
    pub fn reorder(&mut self, ids: &[String]) -> Result<(), String> {
        let mut ordered = Vec::new();
        for id in ids {
            if let Some(index) = self.accounts.iter().position(|item| &item.id == id) {
                ordered.push(self.accounts.remove(index));
            }
        }
        ordered.append(&mut self.accounts);
        self.accounts = ordered;
        self.save_index()
    }

    /// Forgets one account's index entry and its encrypted login file.
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        validate_id(id)?;
        self.accounts.retain(|item| item.id != id);
        self.save_index()?;
        match fs::remove_file(self.login_path(id)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("The saved login file could not be removed.".to_string()),
        }
    }

    /// Decrypts one saved login. A missing file is None; the error never includes login contents.
    pub fn read_login(&self, id: &str) -> Result<Option<SavedLogin>, String> {
        validate_id(id)?;
        let encrypted = match fs::read(self.login_path(id)) {
            Ok(data) => data,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("The saved login could not be read.".to_string()),
        };
        let plain = self.cipher.decrypt(&encrypted)?;
        let value: Value = serde_json::from_slice(&plain)
            .map_err(|_| "The saved login is malformed.".to_string())?;
        let credentials = value
            .get("credentials")
            .and_then(Value::as_str)
            .ok_or_else(|| "The saved login is malformed.".to_string())?;
        let oauth_account = value
            .get("oauthAccount")
            .and_then(Value::as_object)
            .ok_or_else(|| "The saved login is malformed.".to_string())?;
        Ok(Some(SavedLogin {
            credentials: credentials.to_string(),
            oauth_account: oauth_account.clone(),
        }))
    }

    fn login_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.bin"))
    }

    fn save_index(&self) -> Result<(), String> {
        fs::create_dir_all(&self.dir)
            .map_err(|_| "The account folder could not be created.".to_string())?;
        let value = json!({
            "version": 1,
            "accounts": self.accounts.iter().map(account_json).collect::<Vec<_>>(),
            "pendingAdd": self.pending.as_ref().map(pending_json),
        });
        let bytes = serde_json::to_vec_pretty(&value)
            .map_err(|_| "The account index could not be serialized.".to_string())?;
        atomic_write(&self.dir.join("index.json"), &bytes)
    }
}

fn sanitize_accounts(value: &Value) -> Vec<Account> {
    let mut seen: Vec<String> = Vec::new();
    value
        .get("accounts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, item)| account_from_json(item, index))
        .filter(|account| {
            let fresh = !seen.contains(&account.id);
            seen.push(account.id.clone());
            fresh
        })
        .collect()
}

fn sanitize_pending(value: Option<&Value>) -> Option<PendingAdd> {
    let item = value?.as_object()?;
    let started_at = item.get("startedAt")?.as_i64()?;
    let id = |key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .filter(|candidate| validate_id(candidate).is_ok())
            .map(str::to_string)
    };
    Some(PendingAdd {
        started_at,
        replace_id: id("replaceId"),
        previous_id: id("previousId"),
    })
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let temp = path.with_extension("tmp");
    #[cfg(unix)]
    let written = {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temp)
            .and_then(|mut file| {
                file.set_permissions(fs::Permissions::from_mode(0o600))?;
                file.write_all(bytes)
            })
    };
    #[cfg(not(unix))]
    let written = fs::write(&temp, bytes);
    written.map_err(|_| "The account file could not be written.".to_string())?;
    fs::rename(&temp, path).map_err(|_| {
        let _ = fs::remove_file(&temp);
        "The account file could not be replaced.".to_string()
    })
}

fn account_json(account: &Account) -> Value {
    json!({
        "id": account.id,
        "email": account.email,
        "organizationName": account.organization_name,
        "organizationId": account.organization_id,
        "plan": account.plan,
        "label": account.label,
        "color": account.color,
        "enabled": account.enabled,
        "addedAt": account.added_at,
        "lastUsedAt": account.last_used_at,
        "limits": account.limits.as_ref().map(limit_json),
        "needsLogin": account.needs_login,
    })
}

fn pending_json(pending: &PendingAdd) -> Value {
    json!({
        "startedAt": pending.started_at,
        "replaceId": pending.replace_id,
        "previousId": pending.previous_id,
    })
}

fn limit_json(limit: &LimitEntry) -> Value {
    json!({
        "at": limit.at,
        "windows": limit.windows.iter().map(|window| json!({
            "key": window.key,
            "label": window.label,
            "percent": window.percent,
            "resetsAt": window.resets_at,
        })).collect::<Vec<_>>(),
    })
}

fn account_from_json(value: &Value, index: usize) -> Option<Account> {
    let id = value.get("id")?.as_str()?;
    validate_id(id).ok()?;
    let email = value.get("email")?.as_str()?.trim();
    if email.is_empty() {
        return None;
    }
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
    };
    let color = value
        .get("color")
        .and_then(Value::as_str)
        .filter(|candidate| ACCOUNT_COLORS.contains(candidate))
        .unwrap_or(ACCOUNT_COLORS[index % ACCOUNT_COLORS.len()]);
    Some(Account {
        id: id.into(),
        email: email.into(),
        organization_name: text("organizationName"),
        organization_id: text("organizationId"),
        plan: text("plan"),
        label: value
            .get("label")
            .and_then(Value::as_str)
            .and_then(clean_label)
            .unwrap_or_default(),
        color: color.to_string(),
        enabled: value
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        added_at: value.get("addedAt").and_then(Value::as_i64).unwrap_or(0),
        last_used_at: value.get("lastUsedAt").and_then(Value::as_i64),
        limits: value.get("limits").and_then(parse_limit_value),
        needs_login: value
            .get("needsLogin")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn parse_limit_value(value: &Value) -> Option<LimitEntry> {
    let at = value.get("at")?.as_i64()?;
    let windows = value
        .get("windows")?
        .as_array()?
        .iter()
        .filter_map(|item| {
            Some(LimitWindow {
                key: item.get("key")?.as_str()?.to_string(),
                label: item
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                percent: item.get("percent")?.as_f64()?,
                resets_at: item.get("resetsAt").and_then(Value::as_i64),
            })
        })
        .collect::<Vec<_>>();
    (!windows.is_empty()).then_some(LimitEntry { at, windows })
}

impl<C: Cipher> AccountVault<C> {
    /// The ids of the saved accounts, in display order.
    pub fn ids(&self) -> Vec<String> {
        self.accounts
            .iter()
            .map(|account| account.id.clone())
            .collect()
    }
}
