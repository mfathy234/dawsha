//! Covers the request header, request tabs and structured editor controls.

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
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn request_name_bar_edits_inline_and_stays_in_the_rendered_window() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"Shop API","folders":{
            "folder-1":{"name":"catalog","order":["request-1"]}
        },"requests":{
            "request-1":{"id":"request-1","name":"Products","method":"GET","url":"https://example.test/products","kind":"http"}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestName("Catalog list".to_owned())),
    );
    assert_eq!(app.http.request_name, "Catalog list");
    assert!(app.http.request_is_dirty);
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn structured_header_rows_mark_the_request_dirty_and_render_in_the_window() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"API","requests":{
            "request-1":{"id":"request-1","name":"Request","method":"GET","url":"https://example.test","kind":"http","headers":[]}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestSection(
            dawsha_desktop::app::http::RequestSection::Headers,
        )),
    );
    let _task = update(&mut app, Msg::Http(HttpMsg::SetSectionData(
        json!([{"key":"Accept","value":"application/json","description":"Response format","enabled":true}]).to_string(),
    )));
    assert!(app.http.request_is_dirty);
    assert_eq!(app.http.header_count, 1);
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn auth_body_and_settings_forms_render_and_keep_edits() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({"collections":[{"id":"c","name":"API","requests":{
        "r":{"id":"r","name":"Request","method":"POST","url":"https://example.test","kind":"http","auth":{"type":"bearer","token":"secret"},"body":{"type":"raw","text":"{}"},"settings":{"timeoutMs":5000,"followRedirects":true}}
    }}]}));
    app.http.collection_id = Some("c".to_owned());
    let _task = update(&mut app, Msg::Http(HttpMsg::SelectRequest("r".to_owned())));
    for (section, value) in [
        (
            dawsha_desktop::app::http::RequestSection::Authorization,
            json!({"type":"bearer","token":"secret"}),
        ),
        (
            dawsha_desktop::app::http::RequestSection::Body,
            json!({"type":"raw","text":"{\"ok\":true}"}),
        ),
        (
            dawsha_desktop::app::http::RequestSection::Settings,
            json!({"timeoutMs":5000,"followRedirects":true}),
        ),
    ] {
        let _task = update(&mut app, Msg::Http(HttpMsg::SetRequestSection(section)));
        let _task = update(
            &mut app,
            Msg::Http(HttpMsg::SetSectionData(value.to_string())),
        );
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
    assert!(app.http.request_is_dirty);
}
