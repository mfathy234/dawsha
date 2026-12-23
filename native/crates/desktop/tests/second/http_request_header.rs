//! Covers the request header, request tabs and structured editor controls.

use dawsha_desktop::app::{http::HttpMsg, update, App, Msg};
use serde_json::json;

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
