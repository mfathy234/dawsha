//! Covers request and response section selection in the native window.

use dawsha_desktop::app::{
    http::{HttpMsg, RequestSection, ResponseSection},
    update, App, Msg,
};
use serde_json::json;

#[test]
fn request_and_response_sections_follow_the_active_request() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"API","requests":{
            "request-1":{"id":"request-1","name":"Get users","method":"GET","url":"https://example.test/users","headers":[{"key":"Accept","value":"application/json"},{"key":"X-Locale","value":"ar"}]}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );

    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestSection(RequestSection::Headers)),
    );
    assert_eq!(app.http.request_tab, RequestSection::Headers);
    assert_eq!(app.http.header_count, 2);
    let headers: serde_json::Value = serde_json::from_str(&app.http.section_editor.text())
        .expect("headers editor contains valid JSON");
    assert_eq!(headers[1]["value"], "ar");

    app.http.response = Some(json!({
        "status":200,
        "headers":[{"key":"Content-Type","value":"application/json"}],
        "bodyText":"{\"ok\":true}"
    }));
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetResponseSection(ResponseSection::Headers)),
    );
    assert_eq!(app.http.response_tab, ResponseSection::Headers);
}
