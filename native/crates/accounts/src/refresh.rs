//! Limit fetching for every saved account. The active account's token belongs to Claude Code and is only read; saved, inactive logins are refreshed by Dawsha alone.

use crate::cipher::Cipher;
use crate::service::{AccountsService, LIMITS_FETCH_MIN_MS, LIMITS_FETCH_MS};
use crate::usage::{
    access_expired, fetch_usage, oauth_fields, refresh_credentials, HttpSend, RefreshOutcome,
    UsageOutcome,
};
use crate::vault::{Account, SavedLogin};

impl<C: Cipher, H: HttpSend> AccountsService<C, H> {
    /// Fetches limits for every saved account whose reading is old enough. Returns true when any stored account changed.
    /// Nothing is fetched without a usage client, while the keystore is unavailable, or with an add in progress.
    /// `force` (opening the switcher) allows a fetch once a minute instead of once every five.
    pub fn refresh_limits(&mut self, force: bool) -> Result<bool, String> {
        if self.deps.usage.is_none() || self.available().is_some() {
            return Ok(false);
        }
        self.fetch_all(force)
    }

    fn fetch_all(&mut self, force: bool) -> Result<bool, String> {
        self.deps.vault.load()?;
        if self.deps.vault.pending_add().is_some() {
            return Ok(false);
        }
        let mut changed = false;
        let accounts: Vec<Account> = self.deps.vault.accounts().to_vec();
        for account in accounts {
            if account.needs_login {
                continue;
            }
            let window = if force {
                LIMITS_FETCH_MIN_MS
            } else {
                LIMITS_FETCH_MS
            };
            let last = self.fetched_at.get(&account.id).copied().unwrap_or(0);
            if self.now() - last < window {
                continue;
            }
            let before = (account.limits.clone(), account.needs_login);
            let calls = self.network_calls;
            let started_at = self.now();
            self.fetch_one(&account.id)?;
            if self.network_calls != calls {
                self.fetched_at.insert(account.id.clone(), started_at);
            }
            if self
                .deps
                .vault
                .find(&account.id)
                .is_some_and(|after| (after.limits.clone(), after.needs_login) != before)
            {
                changed = true;
            }
        }
        Ok(changed)
    }

    fn fetch_one(&mut self, id: &str) -> Result<(), String> {
        let active = self.active_id.as_deref() == Some(id);
        let token = if active {
            let credentials = self.deps.store.read();
            let fields = oauth_fields(credentials.as_deref());
            let expired = access_expired(&fields, self.now());
            fields.access_token.filter(|_| !expired)
        } else {
            self.fresh_saved_token(id, false)?
        };
        let Some(token) = token else {
            return Ok(());
        };
        let mut outcome = self.usage_call(&token);
        if outcome == UsageOutcome::Unauthorized && !active {
            if let Some(retry) = self.fresh_saved_token(id, true)? {
                outcome = self.usage_call(&retry);
            }
        }
        let UsageOutcome::Ok(limits) = outcome else {
            return Ok(());
        };
        if self.deps.vault.find(id).is_none() {
            return Ok(());
        }
        let stored = limits.clone();
        self.patch_account(id, move |account| {
            account.limits = Some(stored);
            account.needs_login = false;
        })?;
        let newer = self
            .live_limits
            .as_ref()
            .is_none_or(|known| known.at <= limits.at);
        if active && newer {
            self.live_limits = Some(limits);
        }
        Ok(())
    }

    fn usage_call(&mut self, token: &str) -> UsageOutcome {
        self.network_calls += 1;
        let now = self.now();
        match self.deps.usage.as_ref() {
            Some(client) => fetch_usage(client, self.deps.api_base.as_deref(), token, now),
            None => UsageOutcome::Failed,
        }
    }

    /// A usable access token from a saved (inactive) login, refreshing and storing the rotated login first when it has expired.
    fn fresh_saved_token(
        &mut self,
        id: &str,
        force_refresh: bool,
    ) -> Result<Option<String>, String> {
        if self.active_id.as_deref() == Some(id) {
            return Ok(None);
        }
        let _ = self.share_newest(id);
        let account = self.deps.vault.find(id).cloned();
        let login = self.deps.vault.read_login(id).ok().flatten();
        let (Some(account), Some(login)) = (account, login) else {
            return Ok(None);
        };
        let fields = oauth_fields(Some(&login.credentials));
        // Claude renews a login a few minutes before it ends. Where a session can do that, Dawsha waits until it has ended:
        // of two renewals at once, one would be refused.
        let expired = if self.is_shared(id) {
            fields.expires_at.is_some_and(|end| end <= self.now())
        } else {
            access_expired(&fields, self.now())
        };
        if let Some(token) = fields.access_token.filter(|_| !force_refresh && !expired) {
            return Ok(Some(token));
        }
        self.network_calls += 1;
        let now = self.now();
        let refreshed = match self.deps.usage.as_ref() {
            Some(client) => refresh_credentials(
                client,
                self.deps.api_base.as_deref(),
                &login.credentials,
                now,
            ),
            None => RefreshOutcome::Failed,
        };
        match refreshed {
            RefreshOutcome::Ok(credentials) => {
                let token = oauth_fields(Some(&credentials)).access_token;
                let renewed = SavedLogin {
                    credentials,
                    oauth_account: login.oauth_account,
                };
                self.deps.vault.save(
                    Account {
                        needs_login: false,
                        ..account
                    },
                    &renewed,
                )?;
                let _ = self.share_newest(id);
                Ok(token)
            }
            RefreshOutcome::Dead => {
                if !account.needs_login {
                    self.patch_account(id, |item| item.needs_login = true)?;
                }
                Ok(None)
            }
            RefreshOutcome::Failed => Ok(None),
        }
    }
}
