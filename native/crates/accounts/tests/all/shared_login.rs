//! One login in the vault, Claude's main folder and an account's own folder.

use crate::support::{id_for, FakeCipher, FakeHttp, Harness};
use dawsha_accounts::homes::home_dir;
use dawsha_accounts::{sign_in_home, AccountVault, AccountsService, GUARD_MS};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const WORK: &str = "work@x.com";
const ME: &str = "me@x.com";
const HOUR: i64 = 3_600_000;

fn oauth(email: &str) -> Value {
    json!({"emailAddress": email, "organizationUuid": format!("org-{email}"), "accountUuid": email})
}

fn creds(email: &str, token: &str, ends: i64) -> Value {
    json!({
        "claudeAiOauth": {"accessToken": format!("a-{token}"), "refreshToken": format!("r-{token}"),
                          "expiresAt": ends, "accountUuid": email},
        "mcpOAuth": {"kept": token}
    })
}

/// Signs a folder in: its config names `name`, its credentials are `login`.
fn sign_in(dir: &Path, name: &str, login: &Value) {
    fs::create_dir_all(dir).expect("folder");
    let config = json!({"oauthAccount": oauth(name), "numStartups": 1});
    fs::write(dir.join(".claude.json"), config.to_string()).expect("config");
    fs::write(dir.join(".credentials.json"), login.to_string()).expect("credentials");
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("read")).expect("json")
}

/// The refresh token a folder holds, without its "r-"; None when it is signed out.
fn token(dir: &Path) -> Option<String> {
    let login = read(&dir.join(".credentials.json"));
    let token = login.pointer("/claudeAiOauth/refreshToken")?.as_str()?;
    Some(token.trim_start_matches("r-").to_string())
}

fn vault(h: &Harness) -> AccountVault<FakeCipher> {
    let mut vault = AccountVault::new(&h.vault_dir(), FakeCipher { available: true });
    vault.load().expect("load");
    vault
}

fn saved(h: &Harness, email: &str) -> String {
    let login = vault(h).read_login(&id_for(email)).expect("read");
    let login: Value = serde_json::from_str(&login.expect("login").credentials).expect("json");
    let token = login["claudeAiOauth"]["refreshToken"].as_str();
    token.expect("token").trim_start_matches("r-").to_string()
}

fn home(h: &Harness, email: &str) -> PathBuf {
    let home = home_dir(&h.vault_dir(), &id_for(email)).expect("home");
    fs::create_dir_all(&home).expect("folder");
    home
}

/// Work is the main account; Me is saved. Both logins end in one hour. The guard after the switch is over.
fn two(h: &Harness) -> AccountsService<FakeCipher, FakeHttp> {
    let ends = h.clock.get() + HOUR;
    let mut service = h.service(true, true);
    for (email, token) in [(WORK, "w1"), (ME, "m1")] {
        sign_in(&h.base, email, &creds(email, token, ends));
        service.init().expect("init");
        service.save_current().expect("save");
    }
    service.switch_to(&id_for(WORK)).expect("switch");
    h.clock.set(h.clock.get() + GUARD_MS + 1);
    service
}

#[test]
fn an_accounts_folder_is_signed_in_with_its_saved_login() {
    let h = Harness::new("share-start");
    let _service = two(&h);
    let home = home(&h, ME);
    // What a folder nobody signed in to looks like after a start.
    fs::write(home.join(".credentials.json"), r#"{"mcpOAuth":{"own":1}}"#).expect("write");
    fs::write(home.join(".claude.json"), r#"{"numStartups":3}"#).expect("write");
    sign_in_home(&vault(&h), &home, &id_for(ME)).expect("sign in");
    assert_eq!(token(&home).as_deref(), Some("m1"));
    let login = read(&home.join(".credentials.json"));
    assert_eq!(login["mcpOAuth"], json!({"own": 1}));
    let config = read(&home.join(".claude.json"));
    assert_eq!(config, json!({"numStartups": 3, "oauthAccount": oauth(ME)}));
}

#[test]
fn a_newer_login_or_someone_elses_in_the_folder_is_left_alone() {
    let h = Harness::new("share-keep");
    let _service = two(&h);
    let (home, id) = (home(&h, ME), id_for(ME));
    sign_in(&home, ME, &creds(ME, "m2", h.clock.get() + 2 * HOUR));
    sign_in_home(&vault(&h), &home, &id).expect("newer");
    assert_eq!(token(&home).as_deref(), Some("m2"));
    sign_in(&home, "other@x.com", &creds("other@x.com", "o1", 1));
    sign_in_home(&vault(&h), &home, &id).expect("someone else");
    assert_eq!(token(&home).as_deref(), Some("o1"));
}

#[test]
fn a_renewed_login_reaches_every_place_that_uses_it() {
    let h = Harness::new("share-renewed");
    let mut service = two(&h);
    let (home, now) = (home(&h, WORK), h.clock.get());
    sign_in_home(&vault(&h), &home, &id_for(WORK)).expect("sign in");

    sign_in(&home, WORK, &creds(WORK, "w2", now + 2 * HOUR));
    service.keep_in_step().expect("from the session");
    assert_eq!(token(&h.base).as_deref(), Some("w2"));
    assert_eq!(saved(&h, WORK), "w2");
    let main = read(&h.base.join(".credentials.json"));
    assert_eq!(main["mcpOAuth"], json!({"kept": "w1"}));

    sign_in(&h.base, WORK, &creds(WORK, "w3", now + 3 * HOUR));
    service.keep_in_step().expect("from the main folder");
    assert_eq!(token(&home).as_deref(), Some("w3"));
    assert_eq!(saved(&h, WORK), "w3");
    assert_eq!(saved(&h, ME), "m1");
}

#[test]
fn a_switch_uses_the_login_a_session_renewed() {
    let h = Harness::new("share-switch");
    let mut service = two(&h);
    sign_in(
        &home(&h, ME),
        ME,
        &creds(ME, "m2", h.clock.get() + 2 * HOUR),
    );
    service.switch_to(&id_for(ME)).expect("switch");
    assert_eq!(token(&h.base).as_deref(), Some("m2"));
}

#[test]
fn a_folder_that_was_signed_out_stays_so_and_a_mixed_login_is_not_saved() {
    let h = Harness::new("share-out");
    let mut service = two(&h);
    let home = home(&h, ME);
    sign_in(&home, ME, &json!({"mcpOAuth": {}}));
    service.keep_in_step().expect("signed out");
    assert_eq!(token(&home), None);
    // Halfway through a sign-in to another account: the new login beside the old name.
    sign_in(&home, ME, &creds("other@x.com", "o1", i64::MAX / 2));
    service.keep_in_step().expect("halfway");
    assert_eq!(saved(&h, ME), "m1");
}

#[test]
fn dawsha_renews_a_shared_login_only_once_it_has_ended_and_passes_it_on() {
    let h = Harness::new("share-wait");
    let mut service = two(&h);
    let home = home(&h, ME);
    sign_in_home(&vault(&h), &home, &id_for(ME)).expect("sign in");
    let renewals = || {
        let sent = h.http.requests.borrow();
        sent.iter().filter(|r| r.url.ends_with("/token")).count()
    };
    let ends = h.clock.get() - GUARD_MS - 1 + HOUR;

    h.clock.set(ends - 60_000);
    service.refresh_limits(true).expect("a minute before");
    assert_eq!(renewals(), 0, "the session renews it");

    h.clock.set(ends + 60_000);
    h.http.reply(
        200,
        json!({"access_token": "a-m2", "expires_in": 3600, "refresh_token": "r-m2"}),
    );
    service.refresh_limits(true).expect("after the end");
    assert_eq!(renewals(), 1);
    assert_eq!(token(&home).as_deref(), Some("m2"));
    assert_eq!(saved(&h, ME), "m2");
}
