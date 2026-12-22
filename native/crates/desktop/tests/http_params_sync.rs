//! Covers request editing behavior through the native window.

use dawsha_desktop::app::{http::HttpMsg, update, App, Msg};
use serde_json::json;
#[test]
fn query_params_bulk_edit_is_reachable_and_round_trips_disabled_rows() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(
        json!({"collections":[{"id":"c","requests":{"r":{"id":"r","name":"List","method":"GET","url":"https://example.test/items","params":[{"key":"page","value":"2","description":"Page","enabled":true},{"key":"draft","value":"x","description":"","enabled":false}],"pathVariables":[],"headers":[],"body":{"type":"none"},"auth":{"type":"none"},"settings":{}}}}]}),
    );
    app.http.collection_id = Some("c".to_owned());
    let _task = update(&mut app, Msg::Http(HttpMsg::SelectRequest("r".to_owned())));
    let _task = update(&mut app, Msg::Http(HttpMsg::ToggleParamsBulkEdit));
    assert!(app.http.params_bulk_edit);
    assert_eq!(app.http.section_editor.text(), "page:2\n//draft:x");
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_view);
    let _task = update(&mut app, Msg::Http(HttpMsg::ToggleParamsBulkEdit));
    assert!(!app.http.params_bulk_edit);
    assert!(app.http.section_editor.text().contains("draft"));
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn a_typed_query_moves_into_the_params_table_and_leaves_the_address() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(
        json!({"collections":[{"id":"c","requests":{"r":{"id":"r","name":"Search","method":"GET","url":"{{baseUrl}}/search/:kind","params":[{"key":"draft","value":"x","description":"Kept","enabled":false}],"pathVariables":[],"headers":[],"body":{"type":"none"},"auth":{"type":"none"},"settings":{}}}}]}),
    );
    app.http.collection_id = Some("c".to_owned());
    let _task = update(&mut app, Msg::Http(HttpMsg::SelectRequest("r".to_owned())));
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestUrl(
            "{{baseUrl}}/search/:kind?q=Arabic%20text".to_owned(),
        )),
    );
    let _task = update(&mut app, Msg::Http(HttpMsg::SubmitUrl));
    assert_eq!(app.http.request_url, "{{baseUrl}}/search/:kind");
    let section = serde_json::from_str::<serde_json::Value>(&app.http.section_editor.text())
        .unwrap_or_default();
    assert_eq!(section["params"][0]["description"], "Kept");
    assert_eq!(section["params"][1]["key"], "q");
    assert_eq!(section["params"][1]["value"], "Arabic text");
    assert_eq!(section["pathVariables"][0]["key"], "kind");
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn key_value_delete_action_is_exposed_only_for_the_hovered_window_row() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(
        json!({"collections":[{"id":"c","requests":{"r":{"id":"r","name":"List","method":"GET","url":"https://example.test/items","params":[{"key":"page","value":"2","description":"","enabled":false}],"pathVariables":[],"headers":[],"body":{"type":"none"},"auth":{"type":"none"},"settings":{}}}}]}),
    );
    app.http.collection_id = Some("c".to_owned());
    let _task = update(&mut app, Msg::Http(HttpMsg::SelectRequest("r".to_owned())));
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_view);
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::HoverKeyValue(Some("params:0".to_owned()))),
    );
    assert_eq!(app.http.hovered_key_value.as_deref(), Some("params:0"));
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}
