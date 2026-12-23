use dawsha_accounts::usage::refresh_outcome;
use dawsha_accounts::{
    api_base_from_env, refresh_credentials, HttpMethod, HttpReply, HttpRequest, HttpSend,
    RefreshOutcome, UsageOutcome,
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
fn the_api_base_override_trims_and_ignores_empty() {
    assert_eq!(api_base_from_env(None), None);
    assert_eq!(api_base_from_env(Some("  ")), None);
    assert_eq!(
        api_base_from_env(Some("https://x.test//")),
        Some("https://x.test".to_string())
    );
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
