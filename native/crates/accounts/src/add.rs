//! The add-account flow: moves the live login aside, then saves the new one when the person signs in, or puts the old one back.

use crate::cipher::Cipher;
use crate::login::{identity_of, write_oauth_account};
use crate::rotation::account_name;
use crate::service::{AccountsService, Changed, Live};
use crate::usage::HttpSend;
use crate::vault::{PendingAdd, MAX_ACCOUNTS};

impl<C: Cipher, H: HttpSend> AccountsService<C, H> {
    /// Starts adding an account: keeps the live login, then signs Claude Code out locally so the next session asks for a login.
    pub fn begin_add(&mut self, replace_id: Option<&str>) -> Result<Changed, String> {
        if let Some(reason) = self.available() {
            return Err(reason);
        }
        if self.deps.vault.pending_add().is_some() {
            return Err(
                "An account is already being added. Finish or cancel it first.".to_string(),
            );
        }
        if replace_id.is_some_and(|id| self.deps.vault.find(id).is_none()) {
            return Err("That account is no longer saved.".to_string());
        }
        if replace_id.is_none() && self.deps.vault.accounts().len() >= MAX_ACCOUNTS {
            return Err(format!(
                "Dawsha keeps up to {MAX_ACCOUNTS} accounts. Remove one first."
            ));
        }
        let live = self.read_live();
        let mut previous_id = None;
        if live.credentials.is_some() {
            if identity_of(live.oauth.as_ref()).is_none() {
                return Err(
                    "Claude's current login identity could not be read, so it was left unchanged."
                        .to_string(),
                );
            }
            previous_id = Some(self.capture(&live)?.id);
        }
        let started_at = self.now();
        self.deps.vault.set_pending_add(Some(PendingAdd {
            started_at,
            replace_id: replace_id.map(str::to_string),
            previous_id,
        }))?;
        let moved_aside = self
            .deps
            .store
            .clear()
            .and_then(|_| write_oauth_account(&self.deps.paths.config_json, None));
        if moved_aside.is_err() {
            let restored = self.restore(&live);
            self.deps.vault.set_pending_add(None)?;
            let mut message =
                "Claude's login could not be moved aside, so nothing was changed.".to_string();
            if restored.is_err() {
                message.push_str(" The previous login could not be put back.");
            }
            return Err(message);
        }
        self.guard = None;
        self.note_active(None);
        self.changed(None)
    }

    /// Stops adding. A login that arrived meanwhile is kept; otherwise the previous login goes back.
    pub fn cancel_add(&mut self) -> Result<Changed, String> {
        self.finish_add(true)
    }

    pub(crate) fn finish_add(&mut self, cancel: bool) -> Result<Changed, String> {
        let Some(pending) = self.deps.vault.pending_add().cloned() else {
            return self.changed(None);
        };
        let live = self.read_live();
        if live.credentials.is_some() && identity_of(live.oauth.as_ref()).is_some() {
            return self.complete_add(&pending, &live);
        }
        if !cancel {
            return self.changed(None);
        }
        let previous = pending
            .previous_id
            .as_deref()
            .and_then(|id| self.deps.vault.read_login(id).ok().flatten());
        self.deps.vault.set_pending_add(None)?;
        let Some(previous) = previous else {
            return self.changed(Some("Adding was cancelled.".to_string()));
        };
        if let Some(failed) = self.apply(&previous, &live) {
            return Err(failed);
        }
        self.note_active(pending.previous_id.clone());
        self.changed(Some(
            "Adding was cancelled. Your previous login is back.".to_string(),
        ))
    }

    fn complete_add(&mut self, pending: &PendingAdd, live: &Live) -> Result<Changed, String> {
        let before = self.deps.vault.ids();
        let saved = self.capture(live);
        self.deps.vault.set_pending_add(None)?;
        let saved = saved?;
        self.note_active(Some(saved.id.clone()));
        let replaced = pending
            .replace_id
            .as_deref()
            .filter(|id| *id != saved.id)
            .and_then(|id| self.deps.vault.find(id).cloned());
        let message = match replaced {
            Some(replaced) => format!(
                "You signed in as {}, not {}. It was saved as its own account.",
                saved.email, replaced.email
            ),
            None if before.contains(&saved.id) => {
                format!("Updated the login for {}.", account_name(&saved))
            }
            None => format!("Saved {}.", account_name(&saved)),
        };
        let report = self.report()?;
        Ok(Changed {
            report,
            message: Some(message),
            added: Some(saved),
        })
    }
}
