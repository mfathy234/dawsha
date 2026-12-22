//! Covers the first visit draft and unsaved request creation.

use dawsha_desktop::app::{
    http::{HttpLayout, HttpMsg},
    update, App, Msg,
};
use serde_json::json;

#[test]
fn first_visit_starts_with_an_unsaved_request_ready_for_a_url() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::Loaded(Ok((
            json!({"collections":[],"environments":[]}),
            vec![],
            vec![],
            HttpLayout::Side,
            false,
            json!({"tabs":[],"activeId":null}),
        )))),
    );

    assert!(app.http.request_is_new);
    assert!(app.http.request_id.is_none());
    assert!(app.http.request_url.is_empty());
    assert_eq!(app.http.request_method, "GET");
    assert_eq!(
        app.http
            .workspace
            .as_ref()
            .and_then(|workspace| workspace["collections"][0]["requests"].as_object())
            .map(serde_json::Map::len),
        Some(0)
    );

    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestUrl("https://مثال.test".to_owned())),
    );
    assert_eq!(app.http.request_url, "https://مثال.test");
    assert!(app.http.request_id.is_none());
    let first_tab = app
        .http
        .request_tab_id
        .clone()
        .expect("initial draft has a tab id");
    let _task = update(&mut app, Msg::Http(HttpMsg::AddRequest));
    assert!(app.http.request_url.is_empty());
    assert!(app.http.error.is_none());
    let first = app
        .http
        .request_tabs
        .get(&first_tab)
        .expect("first draft remains open");
    let request: serde_json::Value =
        serde_json::from_str(&first.editor_text).expect("draft remains valid");
    assert_eq!(request["url"], "https://مثال.test");
}
