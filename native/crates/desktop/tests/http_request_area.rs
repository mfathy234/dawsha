//! Covers request tabs and the editable request header in the native window.

use dawsha_desktop::app::{
    http::{HttpLayout, HttpMsg},
    update, App, Msg,
};
use serde_json::json;

#[test]
fn request_tabs_url_method_and_layout_are_reachable() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"API","requests":{
            "request-1":{"id":"request-1","name":"Get users","method":"GET","url":"https://example.test/users","kind":"http"}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());

    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );
    assert_eq!(app.http.open_requests, vec!["request-1"]);

    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestUrl(
            "https://example.test/users/مرحبا".to_owned(),
        )),
    );
    let edited: serde_json::Value =
        serde_json::from_str(&app.http.editor.text()).expect("request editor remains valid JSON");
    assert_eq!(edited["url"], "https://example.test/users/مرحبا");

    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestMethod("POST".to_owned())),
    );
    assert_eq!(app.http.request_method, "POST");

    let _task = update(&mut app, Msg::Http(HttpMsg::SetLayout(HttpLayout::Stack)));
    assert_eq!(app.http.layout, HttpLayout::Stack);
    let _task = update(&mut app, Msg::Http(HttpMsg::SetLayout(HttpLayout::Code)));
    assert_eq!(app.http.layout, HttpLayout::Stack);
    assert!(app.http.code_open);
}
