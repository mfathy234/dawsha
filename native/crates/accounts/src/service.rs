//! The account service: saves the live login, switches between saved logins with rollback, and runs the add and cancel flow.

use crate::cipher::Cipher;
use crate::login::{
    identity_of, read_oauth_account, write_oauth_account, CredentialStore, Identity, LoginPaths,
};
use crate::rotation::account_name;
use crate::usage::{HttpSend, LimitEntry, LimitWindow};
use crate::vault::{account_id, Account, AccountVault, PendingAdd, SavedLogin, MAX_ACCOUNTS};
use serde_json::{Map, Value};
use std::collections::HashMap;

/// An add that nobody finishes is undone after this long, putting the previous login back.
pub const ADD_TIMEOUT_MS: i64 = 15 * 60_000;
/// For this long after a switch, a Claude session that writes the old account back into the config is corrected.
pub const GUARD_MS: i64 = 2 * 60_000;
/// Limits are written to the index at most this often while Claude reports them.
pub const LIMITS_SAVE_MS: i64 = 30_000;
/// How old an account's fetched limits may be before the next fetch asks again.
pub const LIMITS_FETCH_MS: i64 = 5 * 60_000;
/// A fetch someone asked for (opening the switcher) is still throttled to this.
pub const LIMITS_FETCH_MIN_MS: i64 = 60_000;
/// Sentence shown when the keystore cannot encrypt saved logins.
pub const NO_KEYSTORE: &str =
    "This computer cannot encrypt saved logins (no system keyring), so Dawsha will not store them.";

/// Everything the service needs from its surroundings, supplied by the caller.
pub struct AccountsServiceDeps<C: Cipher, H: HttpSend> {
    /// The saved-account vault.
    pub vault: AccountVault<C>,
    /// The credential Claude Code uses.
    pub store: Box<dyn CredentialStore>,
    /// Claude's config and credential paths.
    pub paths: LoginPaths,
    /// Why switching cannot work on this platform, or None.
    pub unsupported: Option<String>,
    /// The HTTP boundary for limit fetches; None disables fetching.
    pub usage: Option<H>,
    /// Optional API base override (`DAWSHA_CLAUDE_API_BASE`).
    pub api_base: Option<String>,
    /// Clock in Unix milliseconds.
    pub now: Box<dyn Fn() -> i64>,
}

/// Edits to one saved account's metadata.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountPatch {
    /// New label, already cleaned.
    pub label: Option<String>,
    /// New colour name.
    pub color: Option<String>,
    /// New enabled flag.
    pub enabled: Option<bool>,
}

/// One status reading from a running Claude session.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusReading {
    /// When the reading arrived, in Unix milliseconds.
    pub received_at: i64,
    /// The windows it reported.
    pub windows: Vec<LimitWindow>,
}

/// What the page needs to show the accounts.
#[derive(Clone, Debug, PartialEq)]
pub struct AccountsReport {
    /// False when accounts cannot be stored here; `reason` says why.
    pub available: bool,
    /// The sentence explaining why accounts are unavailable.
    pub reason: Option<String>,
    /// Saved accounts in display order.
    pub accounts: Vec<Account>,
    /// The saved account Claude Code is signed in with now.
    pub active_id: Option<String>,
    /// Who Claude Code is signed in as, read from its config.
    pub live: Option<Identity>,
    /// Since when the active account has been active.
    pub active_since: i64,
    /// An add in progress.
    pub pending_add: Option<PendingAdd>,
}

/// A change that was made, with the report after it and a sentence to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Changed {
    /// The accounts after the change.
    pub report: AccountsReport,
    /// The sentence to show, when there is one.
    pub message: Option<String>,
    /// The account an add just saved, when an add finished.
    pub added: Option<Account>,
}

/// The login Claude Code uses right now, as read from its files.
pub(crate) struct Live {
    pub(crate) credentials: Option<String>,
    pub(crate) oauth: Option<Map<String, Value>>,
    pub(crate) id: Option<String>,
}

/// Protects a just-switched login from a session that writes the old account back.
pub(crate) struct Guard {
    pub(crate) id: String,
    pub(crate) credentials: String,
    pub(crate) until: i64,
}

/// Owns the switch. Claude Code's login is two things: the credential and the `oauthAccount` block of its config.
/// A switch saves the live pair into the account it belongs to, writes the target's pair, checks it, and puts the old pair back if anything failed.
pub struct AccountsService<C: Cipher, H: HttpSend> {
    pub(crate) deps: AccountsServiceDeps<C, H>,
    pub(crate) active_id: Option<String>,
    pub(crate) active_since: i64,
    pub(crate) guard: Option<Guard>,
    pub(crate) live_limits: Option<LimitEntry>,
    pub(crate) limits_saved_at: i64,
    pub(crate) fetched_at: HashMap<String, i64>,
    pub(crate) network_calls: u64,
}

impl<C: Cipher, H: HttpSend> AccountsService<C, H> {
    /// Creates the service; the active account is read by [`AccountsService::init`].
    pub fn new(deps: AccountsServiceDeps<C, H>) -> Self {
        let now = (deps.now)();
        Self {
            deps,
            active_id: None,
            active_since: now,
            guard: None,
            live_limits: None,
            limits_saved_at: 0,
            fetched_at: HashMap::new(),
            network_calls: 0,
        }
    }

    /// Loads the vault and finds the active account.
    pub fn init(&mut self) -> Result<(), String> {
        self.deps.vault.load()?;
        self.active_id = self.read_live().id;
        Ok(())
    }

    pub(crate) fn now(&self) -> i64 {
        (self.deps.now)()
    }

    pub(crate) fn available(&self) -> Option<String> {
        if let Some(reason) = self.deps.unsupported.as_ref() {
            return Some(reason.clone());
        }
        (!self.deps.vault.cipher_available()).then(|| NO_KEYSTORE.to_string())
    }

    pub(crate) fn read_live(&self) -> Live {
        let oauth = read_oauth_account(&self.deps.paths.config_json);
        let id = identity_of(oauth.as_ref())
            .map(|identity| account_id(&identity.email, identity.organization_id.as_deref()))
            .filter(|id| self.deps.vault.find(id).is_some());
        Live {
            credentials: self.deps.store.read(),
            oauth,
            id,
        }
    }

    /// The accounts and who is active, as the page shows them.
    pub fn report(&mut self) -> Result<AccountsReport, String> {
        self.deps.vault.load()?;
        let reason = self.available();
        let oauth = read_oauth_account(&self.deps.paths.config_json);
        let live = identity_of(oauth.as_ref());
        let active_id = self.read_live().id;
        self.note_active(active_id.clone());
        Ok(AccountsReport {
            available: reason.is_none(),
            reason,
            accounts: self
                .deps
                .vault
                .accounts()
                .iter()
                .map(|account| self.shown(account, active_id.as_deref()))
                .collect(),
            active_id,
            live,
            active_since: self.active_since,
            pending_add: self.deps.vault.pending_add().cloned(),
        })
    }

    fn shown(&self, account: &Account, active_id: Option<&str>) -> Account {
        match &self.live_limits {
            Some(limits) if Some(account.id.as_str()) == active_id => Account {
                limits: Some(limits.clone()),
                ..account.clone()
            },
            _ => account.clone(),
        }
    }

    pub(crate) fn note_active(&mut self, id: Option<String>) {
        if id == self.active_id {
            return;
        }
        self.active_id = id;
        self.active_since = self.now();
        self.live_limits = None;
    }

    pub(crate) fn changed(&mut self, message: Option<String>) -> Result<Changed, String> {
        Ok(Changed {
            report: self.report()?,
            message,
            added: None,
        })
    }

    /// Stores the live login under the account it belongs to.
    pub(crate) fn capture(&mut self, live: &Live) -> Result<Account, String> {
        let not_signed_in = "Claude Code is not signed in. Sign in first, then save the account.";
        let identity = identity_of(live.oauth.as_ref());
        let (Some(identity), Some(credentials), Some(oauth)) =
            (identity, live.credentials.as_ref(), live.oauth.as_ref())
        else {
            return Err(not_signed_in.to_string());
        };
        let id = account_id(&identity.email, identity.organization_id.as_deref());
        let known = self.deps.vault.find(&id).cloned();
        if known.is_none() && self.deps.vault.accounts().len() >= MAX_ACCOUNTS {
            return Err(format!(
                "Dawsha keeps up to {MAX_ACCOUNTS} accounts. Remove one first."
            ));
        }
        let now = self.now();
        let account = Account {
            id,
            email: identity.email,
            organization_name: identity.organization_name,
            organization_id: identity.organization_id,
            plan: identity.plan,
            label: known
                .as_ref()
                .map(|item| item.label.clone())
                .unwrap_or_default(),
            color: match &known {
                Some(item) => item.color.clone(),
                None => self.deps.vault.next_color(),
            },
            enabled: known.as_ref().is_none_or(|item| item.enabled),
            added_at: known.as_ref().map_or(now, |item| item.added_at),
            last_used_at: Some(now),
            limits: known.as_ref().and_then(|item| item.limits.clone()),
            needs_login: false,
        };
        let login = SavedLogin {
            credentials: credentials.clone(),
            oauth_account: oauth.clone(),
        };
        self.deps.vault.save(account.clone(), &login)?;
        Ok(account)
    }

    /// Saves the login Claude Code is using now as a saved account (or updates it).
    pub fn save_current(&mut self) -> Result<Changed, String> {
        if let Some(reason) = self.available() {
            return Err(reason);
        }
        let known = self.deps.vault.ids();
        let live = self.read_live();
        let saved = self.capture(&live)?;
        let message = if known.contains(&saved.id) {
            format!("Updated the saved login for {}.", account_name(&saved))
        } else {
            format!("Saved {}.", account_name(&saved))
        };
        self.changed(Some(message))
    }

    /// Writes a login into place and checks it. On failure the previous login is put back; returns the error sentence or None.
    pub(crate) fn apply(&mut self, login: &SavedLogin, previous: &Live) -> Option<String> {
        let Err(detail) = self.write_and_check(login) else {
            return None;
        };
        let mut message =
            "The switch did not complete, so your previous login was put back.".to_string();
        if !detail.is_empty() {
            message.push(' ');
            message.push_str(&detail);
        }
        if self.restore(previous).is_err() {
            message.push_str(" The previous login could not be put back.");
        }
        Some(message)
    }

    fn write_and_check(&self, login: &SavedLogin) -> Result<(), String> {
        let wanted = identity_of(Some(&login.oauth_account));
        self.deps.store.write(&login.credentials)?;
        write_oauth_account(&self.deps.paths.config_json, Some(&login.oauth_account))?;
        let credentials = self.deps.store.read();
        let got = identity_of(read_oauth_account(&self.deps.paths.config_json).as_ref());
        match (got, wanted) {
            (Some(got), Some(wanted))
                if credentials.as_deref() == Some(login.credentials.as_str())
                    && got.email == wanted.email =>
            {
                Ok(())
            }
            _ => Err("The new login did not read back.".to_string()),
        }
    }

    pub(crate) fn restore(&self, previous: &Live) -> Result<(), String> {
        match previous.credentials.as_deref() {
            Some(text) => self.deps.store.write(text)?,
            None => self.deps.store.clear()?,
        }
        write_oauth_account(&self.deps.paths.config_json, previous.oauth.as_ref())
    }

    /// Makes a saved account the active login.
    pub fn switch_to(&mut self, id: &str) -> Result<Changed, String> {
        if let Some(reason) = self.available() {
            return Err(reason);
        }
        let target = self
            .deps
            .vault
            .find(id)
            .cloned()
            .ok_or_else(|| "That account is no longer saved.".to_string())?;
        if self.deps.vault.pending_add().is_some() {
            return Err("Finish or cancel adding an account first.".to_string());
        }
        let live = self.read_live();
        if live.id.as_deref() == Some(id) {
            return self.changed(Some(format!(
                "{} is already active.",
                account_name(&target)
            )));
        }
        // A session on its own account can have renewed it a moment ago.
        let _ = self.share_newest(id);
        let login = self
            .deps
            .vault
            .read_login(id)
            .ok()
            .flatten()
            .ok_or_else(|| {
                format!(
                    "The saved login for {} could not be read. Use Update login to sign in again.",
                    account_name(&target)
                )
            })?;
        if live.id.is_some() {
            self.capture(&live)?;
        }
        if let Some(failed) = self.apply(&login, &live) {
            return Err(failed);
        }
        let now = self.now();
        self.patch_account(id, |account| account.last_used_at = Some(now))?;
        self.note_active(Some(id.to_string()));
        self.guard = Some(Guard {
            id: id.to_string(),
            credentials: login.credentials,
            until: now + GUARD_MS,
        });
        let plan = target
            .plan
            .as_ref()
            .map(|plan| format!(" ({plan})"))
            .unwrap_or_default();
        self.changed(Some(format!(
            "Switched to {}{plan}.",
            account_name(&target)
        )))
    }

    pub(crate) fn patch_account(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut Account),
    ) -> Result<(), String> {
        match self.deps.vault.find(id).cloned() {
            Some(mut account) => {
                change(&mut account);
                self.deps.vault.update(account)
            }
            None => Ok(()),
        }
    }

    /// Edits a saved account's label, colour or enabled flag.
    pub fn update(&mut self, id: &str, patch: AccountPatch) -> Result<Changed, String> {
        if self.deps.vault.find(id).is_none() {
            return Err("That account is no longer saved.".to_string());
        }
        self.patch_account(id, |account| {
            if let Some(label) = patch.label {
                account.label = label;
            }
            if let Some(color) = patch.color {
                account.color = color;
            }
            if let Some(enabled) = patch.enabled {
                account.enabled = enabled;
            }
        })?;
        self.changed(None)
    }

    /// Sets the display order; accounts not named keep their place at the end.
    pub fn reorder(&mut self, ids: &[String]) -> Result<Changed, String> {
        self.deps.vault.reorder(ids)?;
        self.changed(None)
    }

    /// Forgets the saved copy. Claude Code stays signed in as it is: removing never signs anyone out.
    pub fn remove(&mut self, id: &str) -> Result<Changed, String> {
        let account = self
            .deps
            .vault
            .find(id)
            .cloned()
            .ok_or_else(|| "That account is no longer saved.".to_string())?;
        self.deps.vault.remove(id)?;
        if self.guard.as_ref().is_some_and(|guard| guard.id == id) {
            self.guard = None;
        }
        self.changed(Some(format!(
            "Removed {} from Dawsha.",
            account_name(&account)
        )))
    }

    /// Called on a timer. Finishes an add once the person has signed in (or undoes it after [`ADD_TIMEOUT_MS`]),
    /// and for a short while after a switch corrects a session that writes the old account's `oauthAccount` back.
    /// Returns the account an add just saved, if one finished.
    pub fn poll(&mut self) -> Result<Option<Account>, String> {
        self.deps.vault.load()?;
        if let Some(pending) = self.deps.vault.pending_add().cloned() {
            let expired = self.now() - pending.started_at > ADD_TIMEOUT_MS;
            let live = self.read_live();
            if expired || (live.credentials.is_some() && identity_of(live.oauth.as_ref()).is_some())
            {
                return self.finish_add(expired).map(|done| done.added);
            }
            return Ok(None);
        }
        if self
            .guard
            .as_ref()
            .is_some_and(|guard| self.now() > guard.until)
        {
            self.guard = None;
        }
        if let Some((guard_id, guard_credentials)) = self
            .guard
            .as_ref()
            .map(|guard| (guard.id.clone(), guard.credentials.clone()))
        {
            let live = self.read_live();
            if live.credentials.as_deref() != Some(guard_credentials.as_str()) {
                self.guard = None;
            } else if live.id.as_deref() != Some(guard_id.as_str()) {
                if let Some(login) = self.deps.vault.read_login(&guard_id).ok().flatten() {
                    write_oauth_account(&self.deps.paths.config_json, Some(&login.oauth_account))?;
                }
            }
        }
        Ok(None)
    }

    /// Records limits Claude reported. Only readings taken after the active account became active are its own.
    pub fn record_status(&mut self, readings: &[StatusReading]) -> Result<(), String> {
        let Some(id) = self.active_id.clone() else {
            return Ok(());
        };
        let mut fresh: Vec<&StatusReading> = readings
            .iter()
            .filter(|reading| {
                !reading.windows.is_empty() && reading.received_at >= self.active_since
            })
            .collect();
        fresh.sort_by_key(|reading| std::cmp::Reverse(reading.received_at));
        let Some(latest) = fresh.first() else {
            return Ok(());
        };
        if self
            .live_limits
            .as_ref()
            .is_some_and(|known| known.at >= latest.received_at)
        {
            return Ok(());
        }
        self.live_limits = Some(LimitEntry {
            at: latest.received_at,
            windows: latest.windows.clone(),
        });
        let now = self.now();
        if now - self.limits_saved_at < LIMITS_SAVE_MS {
            return Ok(());
        }
        self.limits_saved_at = now;
        let limits = self.live_limits.clone();
        self.patch_account(&id, move |account| account.limits = limits)
    }

    /// The active account's newest reading of its own, for the top bar and the near-limit check.
    pub fn current_limits(&self) -> Option<LimitEntry> {
        self.live_limits.clone().or_else(|| {
            self.active_id
                .as_deref()
                .and_then(|id| self.deps.vault.find(id))
                .and_then(|account| account.limits.clone())
        })
    }

    /// True while something needs quick polling: an add in progress, or the guard after a switch.
    pub fn busy(&self) -> bool {
        self.deps.vault.pending_add().is_some()
            || self
                .guard
                .as_ref()
                .is_some_and(|guard| self.now() <= guard.until)
    }

    /// The active saved account, if any.
    pub fn current_active_id(&self) -> Option<&str> {
        self.active_id.as_deref()
    }

    /// Writes the active account's live limits to the index.
    pub fn flush(&mut self) -> Result<(), String> {
        let Some(id) = self.active_id.clone() else {
            return Ok(());
        };
        let Some(limits) = self.live_limits.clone() else {
            return Ok(());
        };
        self.patch_account(&id, move |account| account.limits = Some(limits))
    }
}
