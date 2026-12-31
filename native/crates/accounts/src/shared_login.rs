//! One saved login in several places: the vault, Claude's main folder and the account's own folder.
//!
//! A renewal replaces the login, and the one before it stops working. So every place gets the newest one.

use crate::cipher::Cipher;
use crate::homes::home_dir;
use crate::login::{
    identity_of, read_credentials, read_oauth_account, write_credentials, write_oauth_account,
};
use crate::service::AccountsService;
use crate::usage::{claude_oauth, oauth_fields, HttpSend};
use crate::vault::{account_id, Account, AccountVault, SavedLogin};
use serde_json::{Map, Value};
use std::path::Path;

/// Signs an account's own folder in with its saved login. A folder that holds a newer one, or someone else's, is left
/// alone; without a usable saved login Claude asks for one in the session.
pub fn sign_in_home<C: Cipher>(
    vault: &AccountVault<C>,
    home: &Path,
    id: &str,
) -> Result<(), String> {
    let Some(login) = vault.read_login(id)? else {
        return Ok(());
    };
    let usable = vault.find(id).is_some_and(|account| !account.needs_login);
    if !usable || !belongs(&login.credentials, &login.oauth_account) {
        return Ok(());
    }
    let path = home.join(".credentials.json");
    let config = home.join(".claude.json");
    let now = read_credentials(&path);
    if has_login(now.as_deref()) {
        let owner = owner_of(read_oauth_account(&config).as_ref());
        let other = owner.is_some_and(|owner| owner != id);
        if other || !is_newer(&login.credentials, now.as_deref()) {
            return Ok(());
        }
    }
    write_credentials(&path, &with_login(now.as_deref(), &login.credentials))?;
    write_oauth_account(&config, Some(&login.oauth_account))
}

impl<C: Cipher, H: HttpSend> AccountsService<C, H> {
    /// Called on a timer: brings every place an account is signed in at to its newest login.
    pub fn keep_in_step(&mut self) -> Result<(), String> {
        self.deps.vault.load()?;
        // While a login is being added or was just switched, the main folder can name the wrong account.
        if self.available().is_some() || self.busy() {
            return Ok(());
        }
        for id in self.deps.vault.ids() {
            // A file that was busy is tried again on the next call.
            let _ = self.share_newest(&id);
        }
        Ok(())
    }

    /// Whether the account's own folder is signed in to it, so a session can renew the login there.
    pub(crate) fn is_shared(&self, id: &str) -> bool {
        self.home_login(id).is_some()
    }

    fn home_login(&self, id: &str) -> Option<String> {
        let home = home_dir(self.deps.vault.dir(), id).ok()?;
        let oauth = read_oauth_account(&home.join(".claude.json"));
        own_login(read_credentials(&home.join(".credentials.json")), oauth, id)
    }

    /// Copies the account's newest login to the places that are signed in to it. A place that was signed out stays so.
    pub(crate) fn share_newest(&mut self, id: &str) -> Result<(), String> {
        let at_home = self.home_login(id);
        let live = self.read_live();
        let at_main = own_login(live.credentials, live.oauth, id).filter(|_| !self.busy());
        if at_home.is_none() && at_main.is_none() {
            return Ok(());
        }
        let (Some(account), Some(saved)) = (
            self.deps.vault.find(id).cloned(),
            self.deps.vault.read_login(id)?,
        ) else {
            return Ok(());
        };
        let mut newest = saved.credentials.clone();
        for login in [&at_home, &at_main].into_iter().flatten() {
            if is_newer(login, Some(&newest)) {
                newest.clone_from(login);
            }
        }
        if is_newer(&newest, Some(&saved.credentials)) {
            let account = Account {
                needs_login: false,
                ..account
            };
            let login = SavedLogin {
                credentials: with_login(Some(&saved.credentials), &newest),
                oauth_account: saved.oauth_account,
            };
            self.deps.vault.save(account, &login)?;
        }
        if let Some(old) = at_home.filter(|old| is_newer(&newest, Some(old))) {
            let path = home_dir(self.deps.vault.dir(), id)?.join(".credentials.json");
            write_credentials(&path, &with_login(Some(&old), &newest))?;
        }
        if let Some(old) = at_main.filter(|old| is_newer(&newest, Some(old))) {
            self.deps.store.write(&with_login(Some(&old), &newest))?;
        }
        Ok(())
    }
}

fn has_login(credentials: Option<&str>) -> bool {
    oauth_fields(credentials).refresh_token.is_some()
}

/// A renewed login ends later than the one it replaces.
fn is_newer(login: &str, than: Option<&str>) -> bool {
    has_login(Some(login))
        && (!has_login(than)
            || oauth_fields(Some(login)).expires_at > oauth_fields(than).expires_at)
}

/// The credentials with the login of `from`. The rest, such as the sign-ins of MCP servers, stays as it is.
fn with_login(credentials: Option<&str>, from: &str) -> String {
    let oauth = |text| claude_oauth(text).unwrap_or_default();
    let mut data = credentials.map(|text| oauth(text).0).unwrap_or_default();
    data.insert("claudeAiOauth".into(), Value::Object(oauth(from).1));
    Value::Object(data).to_string()
}

fn owner_of(oauth: Option<&Map<String, Value>>) -> Option<String> {
    identity_of(oauth).map(|who| account_id(&who.email, who.organization_id.as_deref()))
}

/// The credentials, when they are a login to this account.
fn own_login(
    credentials: Option<String>,
    oauth: Option<Map<String, Value>>,
    id: &str,
) -> Option<String> {
    let oauth = oauth.filter(|oauth| owner_of(Some(oauth)).as_deref() == Some(id))?;
    credentials.filter(|text| has_login(Some(text)) && belongs(text, &oauth))
}

/// Whether the two halves of a login are of the same account. Claude writes them one after the other, so a sign-in in
/// progress can pair the new login with the old name. A login that does not say whose it is, is not shared.
fn belongs(credentials: &str, oauth: &Map<String, Value>) -> bool {
    let account =
        claude_oauth(credentials).and_then(|(_, login)| login.get("accountUuid").cloned());
    account.is_some() && account.as_ref() == oauth.get("accountUuid")
}
