use dawsha_accounts::usage::{parse_iso_millis, token_url, usage_url};
use dawsha_accounts::usage::{refresh_outcome, usage_request};
use dawsha_accounts::{
    access_expired, api_base_from_env, oauth_fields, parse_usage, refresh_credentials, HttpMethod,
    HttpReply, HttpRequest, HttpSend, RefreshOutcome, UsageOutcome,
};
use serde_json::{json, Value};
use std::cell::RefCell;

struct Scripted {
    reply: Option<HttpReply>,
    sent: RefCell<Vec<HttpRequest>>,
}

impl HttpSend for Scripted {
    fn send(&self, request: &HttpRequest) -> Option<HttpReply> {
        self.sent.borrow_mut().push(request.clone());
        self.reply.clone()
    }
}

fn scripted(status: u16, body: Value) -> Scripted {
    Scripted {
        reply: Some(HttpReply {
            status,
            body: Some(body),
        }),
        sent: RefCell::new(Vec::new()),
    }
}

const EPOCH_2000: i64 = 946_684_800_000;

#[test]
fn parses_usage_clamps_percentages_and_reads_resets() {
    let usage = json!({"five_hour": {"utilization": 108.0, "resets_at": "2000-01-01T00:00:00Z"}, "seven_day": {"utilization": -4.0}});
    let entry = parse_usage(&usage, 100).expect("valid usage");
    assert_eq!(entry.at, 100);
    assert_eq!(entry.windows[0].percent, 100.0);
    assert_eq!(entry.windows[0].resets_at, Some(EPOCH_2000));
    assert_eq!(entry.windows[1].percent, 0.0);
    assert_eq!(entry.windows[1].resets_at, None);
}

#[test]
fn usage_without_a_usable_window_is_none() {
    assert!(parse_usage(&json!({}), 1).is_none());
    assert!(parse_usage(&json!({"five_hour": {"utilization": "high"}}), 1).is_none());
    assert!(parse_usage(&json!(null), 1).is_none());
}

#[test]
fn parses_iso_times_with_fractions_and_offsets() {
    assert_eq!(parse_iso_millis("2000-01-01T00:00:00Z"), Some(EPOCH_2000));
    assert_eq!(
        parse_iso_millis("2000-01-01T03:00:00+03:00"),
        Some(EPOCH_2000)
    );
    assert_eq!(
        parse_iso_millis("2000-01-01T00:00:00.250Z"),
        Some(EPOCH_2000 + 250)
    );
    assert_eq!(parse_iso_millis("2000-13-01T00:00:00Z"), None);
    assert_eq!(parse_iso_millis("2000-01-01T25:00:00Z"), None);
    assert_eq!(parse_iso_millis("not a time"), None);
    assert_eq!(parse_iso_millis(""), None);
}

#[test]
fn usage_outcomes_follow_the_status() {
    let limits = |status, body: Option<Value>| {
        let reply = HttpReply { status, body };
        dawsha_accounts::usage::usage_outcome(Some(&reply), 5)
    };
    assert_eq!(limits(401, None), UsageOutcome::Unauthorized);
    assert_eq!(
        limits(500, Some(json!({"five_hour": {"utilization": 1}}))),
        UsageOutcome::Failed
    );
    assert_eq!(limits(200, Some(json!("garbage"))), UsageOutcome::Failed);
    assert_eq!(limits(200, None), UsageOutcome::Failed);
    assert!(matches!(
        limits(200, Some(json!({"five_hour": {"utilization": 9}}))),
        UsageOutcome::Ok(_)
    ));
    assert_eq!(
        dawsha_accounts::usage::usage_outcome(None, 5),
        UsageOutcome::Failed
    );
}

#[test]
fn fetch_usage_sends_the_bearer_token_and_the_beta_header() {
    let client = scripted(200, json!({"five_hour": {"utilization": 3}}));
    let outcome = dawsha_accounts::fetch_usage(&client, Some("https://stand-in.test"), "tok", 9);
    assert!(matches!(outcome, UsageOutcome::Ok(_)));
    let sent = client.sent.borrow();
    assert_eq!(sent[0].url, "https://stand-in.test/api/oauth/usage");
    assert!(sent[0]
        .headers
        .contains(&("Authorization".into(), "Bearer tok".into())));
    assert!(sent[0]
        .headers
        .contains(&("anthropic-beta".into(), "oauth-2025-04-20".into())));
    assert_eq!(sent[0].timeout_ms, 10_000);
}

#[test]
fn the_default_endpoints_are_the_anthropic_ones() {
    assert_eq!(usage_url(None), "https://api.anthropic.com/api/oauth/usage");
    assert_eq!(
        token_url(None),
        "https://platform.claude.com/v1/oauth/token"
    );
    assert_eq!(
        usage_request(None, "t").url,
        "https://api.anthropic.com/api/oauth/usage"
    );
}

#[test]
fn the_api_base_override_trims_and_ignores_empty() {
    assert_eq!(api_base_from_env(None), None);
    assert_eq!(api_base_from_env(Some("  ")), None);
    assert_eq!(
        api_base_from_env(Some("https://x.test//")),
        Some("https://x.test".to_string())
    );
}

#[test]
fn a_missing_refresh_token_is_dead_and_sends_nothing() {
    let client = scripted(200, json!({}));
    let outcome = refresh_credentials(&client, None, r#"{"claudeAiOauth":{"accessToken":"a"}}"#, 1);
    assert_eq!(outcome, RefreshOutcome::Dead);
    assert!(client.sent.borrow().is_empty());
    let unreadable = refresh_credentials(&client, None, "not json", 1);
    assert_eq!(unreadable, RefreshOutcome::Failed);
    assert!(client.sent.borrow().is_empty());
}

#[test]
fn a_token_request_carries_the_refresh_token_and_client_id() {
    let client = scripted(200, json!({"access_token": "new", "expires_in": 3600}));
    let outcome = refresh_credentials(
        &client,
        Some("https://stand-in.test"),
        r#"{"claudeAiOauth":{"refreshToken":"rt"}}"#,
        1_000,
    );
    assert!(matches!(outcome, RefreshOutcome::Ok(_)));
    let sent = client.sent.borrow();
    assert_eq!(sent[0].method, HttpMethod::Post);
    assert_eq!(sent[0].url, "https://stand-in.test/v1/oauth/token");
    let body: Value =
        serde_json::from_str(sent[0].body.as_deref().unwrap_or("")).expect("json body");
    assert_eq!(body["refresh_token"], "rt");
    assert_eq!(body["client_id"], "9d1c250a-e61b-44d9-88ed-5944d1962f5e");
}

#[test]
fn refused_grants_are_dead_and_other_failures_are_not() {
    let credentials = r#"{"claudeAiOauth":{"refreshToken":"rt"}}"#;
    let refused = |status, body: Value| {
        let reply = HttpReply {
            status,
            body: Some(body),
        };
        refresh_outcome(credentials, Some(&reply), 1)
    };
    assert_eq!(
        refused(400, json!({"error": "invalid_grant"})),
        RefreshOutcome::Dead
    );
    assert_eq!(
        refused(401, json!({"error": "invalid_client"})),
        RefreshOutcome::Dead
    );
    assert_eq!(
        refused(500, json!({"error": "server_error"})),
        RefreshOutcome::Failed
    );
    assert_eq!(
        refresh_outcome(credentials, None, 1),
        RefreshOutcome::Failed
    );
}

#[test]
fn a_renewed_credential_keeps_other_fields_and_splits_scopes() {
    let credentials = r#"{"keep":true,"claudeAiOauth":{"accessToken":"old","refreshToken":"rt","subscriptionType":"max"}}"#;
    let reply = HttpReply {
        status: 200,
        body: Some(json!({"access_token": "new", "expires_in": 3600, "scope": "a b"})),
    };
    let RefreshOutcome::Ok(text) = refresh_outcome(credentials, Some(&reply), 1_000) else {
        panic!("a valid token reply should renew the login");
    };
    let value: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value["keep"], true);
    assert_eq!(value["claudeAiOauth"]["accessToken"], "new");
    assert_eq!(value["claudeAiOauth"]["refreshToken"], "rt");
    assert_eq!(value["claudeAiOauth"]["subscriptionType"], "max");
    assert_eq!(value["claudeAiOauth"]["expiresAt"], 3_601_000);
    assert_eq!(value["claudeAiOauth"]["scopes"], json!(["a", "b"]));
}

#[test]
fn a_reply_without_an_access_token_is_a_failure() {
    let credentials = r#"{"claudeAiOauth":{"refreshToken":"rt"}}"#;
    let reply = HttpReply {
        status: 200,
        body: Some(json!({"expires_in": 60})),
    };
    assert_eq!(
        refresh_outcome(credentials, Some(&reply), 1),
        RefreshOutcome::Failed
    );
}

#[test]
fn oauth_fields_read_tokens_and_expiry_with_a_margin() {
    let fields = oauth_fields(Some(
        r#"{"claudeAiOauth":{"accessToken":"a","refreshToken":"r","expiresAt":10000000}}"#,
    ));
    assert_eq!(fields.access_token.as_deref(), Some("a"));
    assert_eq!(fields.refresh_token.as_deref(), Some("r"));
    assert_eq!(fields.expires_at, Some(10_000_000));
    assert!(access_expired(&fields, 10_000_000 - 4 * 60_000));
    assert!(!access_expired(&fields, 10_000_000 - 6 * 60_000));
    let empty = oauth_fields(None);
    assert_eq!(empty.access_token, None);
    assert!(!access_expired(&empty, i64::MAX / 2));
}
