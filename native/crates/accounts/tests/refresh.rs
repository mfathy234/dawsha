mod common;

use common::{creds, id_for, Harness, FAR_FUTURE};
use dawsha_accounts::service::LIMITS_FETCH_MS;
use dawsha_accounts::{HttpMethod, SavedLogin};
use serde_json::json;
use std::fs;

fn usage_body(five: f64) -> serde_json::Value {
    json!({"five_hour": {"utilization": five, "resets_at": "2026-12-20T00:00:00Z"}, "seven_day": {"utilization": 10.0}})
}

fn two_accounts(
    h: &Harness,
    personal_expires: i64,
) -> dawsha_accounts::AccountsService<common::FakeCipher, common::FakeHttp> {
    let mut service = h.service(true, true);
    h.sign_in("work@acme.com", "w1");
    service.init().expect("init");
    service.save_current().expect("save work");
    fs::write(&h.paths.credentials, creds("p1", personal_expires)).expect("personal login");
    h.sign_in_with("me@gmail.com", "p1", h.config());
    fs::write(&h.paths.credentials, creds("p1", personal_expires)).expect("personal login");
    service.save_current().expect("save personal");
    service
        .switch_to(&id_for("work@acme.com"))
        .expect("switch to work");
    service
}

fn stored_limits(h: &Harness, id: &str) -> Option<dawsha_accounts::LimitEntry> {
    let mut vault =
        dawsha_accounts::AccountVault::new(&h.vault_dir(), common::FakeCipher { available: true });
    vault.load().expect("load");
    vault.find(id).and_then(|account| account.limits.clone())
}

#[test]
fn fetches_an_inactive_accounts_limits_with_its_saved_token() {
    let h = Harness::new("fetch-inactive");
    let mut service = two_accounts(&h, FAR_FUTURE);
    h.http.reply(200, usage_body(0.0));
    h.http.reply(200, usage_body(42.0));
    assert!(service.refresh_limits(true).expect("refresh"));
    let sent = h.http.requests.borrow();
    let request = sent.last().expect("a usage request");
    assert_eq!(request.method, HttpMethod::Get);
    assert_eq!(request.url, "https://usage.test/api/oauth/usage");
    assert!(request
        .headers
        .iter()
        .any(|(name, value)| name == "Authorization" && value == "Bearer a-p1"));
    drop(sent);
    let limits = stored_limits(&h, &id_for("me@gmail.com")).expect("limits stored");
    assert_eq!(limits.windows[0].percent, 42.0);
}

#[test]
fn never_refreshes_the_active_token_only_reads_it() {
    let h = Harness::new("active-expired");
    let mut service = h.service(true, true);
    h.sign_in("work@acme.com", "w1");
    fs::write(&h.paths.credentials, creds("w1", 1)).expect("expired active login");
    service.init().expect("init");
    service.save_current().expect("save");
    let before = h.http.sent();
    service.refresh_limits(true).expect("refresh");
    assert_eq!(
        h.http.sent(),
        before,
        "an expired active token sends nothing"
    );
}

#[test]
fn an_expired_saved_token_is_renewed_and_the_rotated_login_stored_first() {
    let h = Harness::new("renew");
    let mut service = two_accounts(&h, 1);
    h.http.reply(200, usage_body(0.0));
    h.http.reply(200, json!({"access_token": "a-new", "expires_in": 3600, "refresh_token": "r-new", "scope": "user:profile user:inference"}));
    h.http.reply(200, usage_body(7.0));
    service.refresh_limits(true).expect("refresh");
    let sent = h.http.requests.borrow();
    assert_eq!(sent[1].url, "https://usage.test/v1/oauth/token");
    assert_eq!(sent[1].method, HttpMethod::Post);
    let body: serde_json::Value =
        serde_json::from_str(sent[1].body.as_deref().expect("body")).expect("json");
    assert_eq!(body["refresh_token"], "r-p1");
    assert_eq!(body["grant_type"], "refresh_token");
    assert!(sent[2]
        .headers
        .iter()
        .any(|(name, value)| name == "Authorization" && value == "Bearer a-new"));
    drop(sent);
    let mut vault =
        dawsha_accounts::AccountVault::new(&h.vault_dir(), common::FakeCipher { available: true });
    vault.load().expect("load");
    let login: SavedLogin = vault
        .read_login(&id_for("me@gmail.com"))
        .expect("read")
        .expect("login");
    let renewed: serde_json::Value = serde_json::from_str(&login.credentials).expect("json");
    assert_eq!(renewed["claudeAiOauth"]["accessToken"], "a-new");
    assert_eq!(renewed["claudeAiOauth"]["refreshToken"], "r-new");
    assert_eq!(
        renewed["claudeAiOauth"]["scopes"],
        json!(["user:profile", "user:inference"])
    );
    assert!(
        !vault
            .find(&id_for("me@gmail.com"))
            .expect("account")
            .needs_login
    );
}

#[test]
fn a_refused_refresh_marks_the_account_as_needing_login_and_sends_nothing_more() {
    let h = Harness::new("dead");
    let mut service = two_accounts(&h, 1);
    h.http.reply(200, usage_body(0.0));
    h.http.reply(400, json!({"error": "invalid_grant"}));
    service.refresh_limits(true).expect("refresh");
    let mut vault =
        dawsha_accounts::AccountVault::new(&h.vault_dir(), common::FakeCipher { available: true });
    vault.load().expect("load");
    assert!(
        vault
            .find(&id_for("me@gmail.com"))
            .expect("account")
            .needs_login
    );
    let for_saved_login = |h: &Harness| {
        h.http
            .requests
            .borrow()
            .iter()
            .filter(|request| {
                request.url.ends_with("/token")
                    || request
                        .headers
                        .iter()
                        .any(|(_, value)| value.contains("a-p1") || value.contains("r-p1"))
            })
            .count()
    };
    let sent = for_saved_login(&h);
    h.clock.set(h.clock.get() + LIMITS_FETCH_MS + 1);
    service.refresh_limits(true).expect("refresh again");
    assert_eq!(
        for_saved_login(&h),
        sent,
        "a dead login waits for Update login"
    );
}

#[test]
fn a_refused_access_token_is_refreshed_once_and_retried() {
    let h = Harness::new("retry-401");
    let mut service = two_accounts(&h, FAR_FUTURE);
    h.http.reply(200, usage_body(0.0));
    h.http.reply(401, json!({}));
    h.http
        .reply(200, json!({"access_token": "a-fresh", "expires_in": 60}));
    h.http.reply(200, usage_body(55.0));
    service.refresh_limits(true).expect("refresh");
    assert_eq!(h.http.sent(), 4);
    let limits = stored_limits(&h, &id_for("me@gmail.com")).expect("limits stored");
    assert_eq!(limits.windows[0].percent, 55.0);
}

#[test]
fn limits_are_fetched_once_per_window_unless_forced() {
    let h = Harness::new("throttle");
    let mut service = two_accounts(&h, FAR_FUTURE);
    h.http.reply(200, usage_body(1.0));
    service.refresh_limits(false).expect("first");
    let after_first = h.http.sent();
    service.refresh_limits(false).expect("second");
    assert_eq!(
        h.http.sent(),
        after_first,
        "inside five minutes nothing is asked for"
    );
    h.clock.set(h.clock.get() + LIMITS_FETCH_MS + 1);
    h.http.reply(200, usage_body(2.0));
    service.refresh_limits(false).expect("after five minutes");
    assert!(h.http.sent() > after_first);
}

#[test]
fn a_forced_fetch_is_allowed_once_a_minute() {
    let h = Harness::new("forced");
    let mut service = two_accounts(&h, FAR_FUTURE);
    h.http.reply(200, usage_body(1.0));
    service.refresh_limits(true).expect("first");
    let after_first = h.http.sent();
    h.clock.set(h.clock.get() + 30_000);
    service.refresh_limits(true).expect("too soon");
    assert_eq!(h.http.sent(), after_first);
    h.clock.set(h.clock.get() + 31_000);
    h.http.reply(200, usage_body(3.0));
    service.refresh_limits(true).expect("after a minute");
    assert!(h.http.sent() > after_first);
}

#[test]
fn nothing_is_fetched_without_a_usage_client() {
    let h = Harness::new("no-client");
    let mut service = h.service(true, false);
    h.sign_in("work@acme.com", "w1");
    service.init().expect("init");
    service.save_current().expect("save");
    assert!(!service.refresh_limits(true).expect("refresh"));
    assert_eq!(h.http.sent(), 0);
}
