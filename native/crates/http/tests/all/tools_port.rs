use dawsha_http::{
    cookie_domains, delete_collection, delete_cookie, generate_snippet, load_tabs, parse_curl,
    save_collection, save_environment, save_globals, save_tabs, Cookie,
};
use serde_json::json;

#[test]
fn imports_curl_flags_unicode_and_moves_bearer_token_to_secret_variables() {
    let imported = parse_curl(
        "curl -X POST -H 'Authorization: Bearer token-value' -H 'Content-Type: application/json' --data-raw '{\"name\":\"مرحبا\"}' https://example.test/api",
        true,
    )
    .expect("the cURL command should parse");

    assert!(imported.moved_token);
    assert_eq!(
        imported.secrets.get("token"),
        Some(&"token-value".to_owned())
    );
    assert_eq!(imported.request["method"], "POST");
    assert_eq!(imported.request["body"]["text"], "{\"name\":\"مرحبا\"}");
    assert!(imported.request["headers"]
        .as_array()
        .is_some_and(|headers| headers
            .iter()
            .all(|header| header["key"] != "Authorization")));
    let query = parse_curl("curl https://example.test/items?token=a=b", true)
        .expect("query URL should remain intact");
    assert_eq!(query.request["url"], "https://example.test/items?token=a=b");
}

#[test]
fn curl_rejects_unclosed_quotes_and_agent_file_references() {
    assert!(parse_curl("curl 'https://example.test", true).is_err());
    assert!(parse_curl(
        "curl --data-binary @private.txt https://example.test",
        false
    )
    .is_err());
    assert!(parse_curl("", true).is_err());
    let windows = parse_curl(
        "curl --data-binary '@C:\\Users\\demo\\body.json' https://example.test",
        true,
    )
    .expect("Windows file path should parse");
    assert_eq!(
        windows.request["body"]["file"],
        "C:\\Users\\demo\\body.json"
    );
}

#[test]
fn snippets_keep_enabled_headers_and_render_http_and_fetch() {
    let request = json!({
        "id":"r", "kind":"http", "method":"POST", "url":"https://example.test/items",
        "params":[], "pathVariables":[], "headers":[
            {"key":"X-Name","value":"مرحبا","enabled":true},
            {"key":"X-Skip","value":"no","enabled":false}
        ], "auth":{"type":"none"}, "body":{"type":"raw","text":"{}","language":"json"}, "settings":{}
    });
    let http = generate_snippet(&request, "http").expect("HTTP snippet should render");
    let fetch = generate_snippet(&request, "fetch").expect("fetch snippet should render");
    assert!(http.contains("X-Name: مرحبا"));
    assert!(!http.contains("X-Skip"));
    assert!(fetch.contains("await fetch("));
}

#[test]
fn cookie_rows_group_by_domain_and_delete_exact_cookie_identity() {
    let cookie = Cookie {
        name: "sid".into(),
        value: "private".into(),
        domain: ".example.test".into(),
        path: "/api".into(),
        expires: None,
        http_only: true,
        secure: true,
    };
    let mut jar = vec![cookie];
    let grouped = cookie_domains(&jar);
    assert_eq!(grouped["example.test"][0].value, "••••");
    assert!(delete_cookie(&mut jar, "sid", ".example.test", "/api"));
    assert!(!delete_cookie(&mut jar, "sid", ".example.test", "/api"));
}

#[test]
fn saved_tabs_and_workspace_saves_preserve_secrets_and_validate_empty_values() {
    let mut state = json!({"tabs":[],"activeTab":null});
    let tabs = json!({"tabs":[{"id":"tab-1","draft":{"name":"مرحبا"},"baseline":null,"collectionId":null,"parentId":null}],"activeId":"tab-1"});
    save_tabs(&mut state, &tabs).expect("save tabs");
    assert_eq!(load_tabs(&state), tabs);
    assert!(save_tabs(&mut state, &json!({"tabs":[{"draft":{}}],"activeId":null})).is_err());
    let mut workspace = json!({"environments":[{"id":"e","name":"Local","variables":[{"key":"token","type":"secret","currentValue":"saved"}]}],"globals":[{"key":"password","type":"secret","currentValue":"old"}]});
    save_environment(&mut workspace, json!({"id":"e","name":"Local","variables":[{"key":"token","type":"secret","currentValue":""}]})).expect("save environment");
    save_globals(
        &mut workspace,
        json!([{"key":"password","type":"secret","currentValue":""}]),
    )
    .expect("save globals");
    assert_eq!(
        workspace["environments"][0]["variables"][0]["currentValue"],
        "saved"
    );
    assert_eq!(workspace["globals"][0]["currentValue"], "old");
}

#[test]
fn collection_save_preserves_children_and_delete_requires_existing_id() {
    let mut workspace = json!({"collections":[{"id":"c","name":"Old","order":["r"],"folders":{},"requests":{"r":{"id":"r"}}}]});
    save_collection(&mut workspace, json!({"id":"c","name":"New"})).expect("save collection");
    assert_eq!(workspace["collections"][0]["name"], "New");
    assert!(workspace["collections"][0]["requests"].get("r").is_some());
    delete_collection(&mut workspace, "c").expect("delete collection");
    assert!(delete_collection(&mut workspace, "c").is_err());
}
