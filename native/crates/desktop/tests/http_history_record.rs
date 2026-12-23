//! Covers HTTP history entries captured from the sent request.

use dawsha_desktop::app::{http::HttpMsg, update, App, Msg};
use serde_json::json;

#[test]
fn history_records_sent_request_metadata_not_late_editor_contents() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "activeEnvironmentId":"env-1",
        "environments":[{"id":"env-1","variables":[{"key":"apiToken","currentValue":"secret-token-123","type":"secret"}]}],
        "collections":[{"id":"collection-1","name":"API","requests":{
            "request-1":{"id":"request-1","name":"First","method":"POST","url":"https://example.test/{{apiToken}}","body":{"type":"raw","raw":"secret-token-123"}}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());
    app.http.history.push(json!({"id":"older"}));
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );
    let _task = update(&mut app, Msg::Http(HttpMsg::Send));
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestUrl(
            "https://example.test/edited".to_owned(),
        )),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::Sent(Ok(json!({
            "status":201,
            "timing":{"totalMs":37},
            "bodyBytes":11,
            "sent":{"url":"https://example.test/secret-token-123"}
        })))),
    );

    let entry = &app.http.history[0];
    assert_eq!(entry["method"], "POST");
    assert_eq!(entry["url"], "https://example.test/••••");
    assert_eq!(entry["status"], 201);
    assert_eq!(entry["totalMs"], 37);
    assert_eq!(entry["bodyBytes"], 11);
    assert_eq!(entry["requestId"], "request-1");
    assert!(entry.get("request").is_none());
    assert!(!entry["response"].to_string().contains("secret-token-123"));
    assert_eq!(app.http.history[1]["id"], "older");
}
