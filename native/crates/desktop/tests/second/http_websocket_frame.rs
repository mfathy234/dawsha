//! Covers the shared WebSocket request frame and message log in the native window.

use dawsha_desktop::app::{http::HttpMsg, update, App, Msg};
use serde_json::json;

#[test]
fn websocket_uses_request_header_composer_and_live_log_state() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"Sockets","requests":{
            "request-1":{"id":"request-1","name":"Events","method":"GET","url":"wss://example.test/events","kind":"http"}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestMethod("WS".to_owned())),
    );
    assert_eq!(app.http.request_kind, "websocket");

    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::WebSocketMessage("مرحبا".to_owned())),
    );
    assert_eq!(app.http.sockets["request-1"].message, "مرحبا");

    app.http
        .sockets
        .entry("request-1".to_owned())
        .or_default()
        .connection = Some("connection-1".to_owned());
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::WebSocketEvent(json!({
            "connectionId":"connection-1",
            "kind":"message-in",
            "at":123,
            "text":"مرحبا"
        }))),
    );
    assert_eq!(app.http.sockets["request-1"].log.len(), 1);
    assert_eq!(app.http.sockets["request-1"].log[0]["text"], "مرحبا");
}
