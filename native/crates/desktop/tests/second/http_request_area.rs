//! Covers request tabs and the editable request header in the native window.

use dawsha_desktop::app::{http::HttpMsg, update, App, Msg};
use iced::keyboard::{key::Physical, Event, Key, Location};
use serde_json::json;

#[test]
fn http_keyboard_shortcuts_work_once_for_the_window_key_event() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.layout = dawsha_desktop::app::Layout::Http;
    app.http.workspace = Some(
        json!({"collections":[{"id":"c","name":"API","order":[],"requests":{},"folders":{}}]}),
    );
    app.http.collection_id = Some("c".to_owned());
    let _task = update(&mut app, Msg::Http(HttpMsg::AddRequest));
    let initial = app.http.open_requests.len();
    let key_event = |character: &str, repeat: bool| {
        Msg::Key(Event::KeyPressed {
            key: Key::Character(character.into()),
            modified_key: Key::Character(character.into()),
            physical_key: Physical::Unidentified(iced::keyboard::key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: dawsha_desktop::input::PRIMARY,
            text: None,
            repeat,
        })
    };
    let _task = update(&mut app, key_event("t", false));
    let after_shortcut = app.http.open_requests.len();
    let _task = update(&mut app, key_event("t", true));
    assert_eq!(after_shortcut, initial + 1);
    assert_eq!(app.http.open_requests.len(), after_shortcut);
    let _task = update(
        &mut app,
        Msg::Key(Event::KeyPressed {
            key: Key::Named(iced::keyboard::key::Named::Enter),
            modified_key: Key::Named(iced::keyboard::key::Named::Enter),
            physical_key: Physical::Unidentified(iced::keyboard::key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: dawsha_desktop::input::PRIMARY,
            text: None,
            repeat: false,
        }),
    );
    assert!(
        !app.http.sending,
        "Ctrl+Enter must keep an empty URL unsent"
    );
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn switching_requests_keeps_each_unsaved_request_edit_and_response() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"API","requests":{
            "request-1":{"id":"request-1","name":"First","method":"GET","url":"https://example.test/first","kind":"http"},
            "request-2":{"id":"request-2","name":"Second","method":"POST","url":"https://example.test/second","kind":"http"}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());

    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestUrl(
            "https://example.test/edited".to_owned(),
        )),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestName(
            "\u{0637}\u{0644}\u{0628}".to_owned(),
        )),
    );
    app.http.response = Some(json!({"status": 200, "body": "first response"}));
    app.http.response_tab = dawsha_desktop::app::http::ResponseSection::Headers;
    app.http.response_raw = true;
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-2".to_owned())),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestName("Second edited".to_owned())),
    );
    app.http.response_tab = dawsha_desktop::app::http::ResponseSection::Body;
    app.http.response_raw = false;
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::ActivateRequest("request-1".to_owned())),
    );

    assert_eq!(app.http.request_url, "https://example.test/edited");
    assert_eq!(
        app.http
            .response
            .as_ref()
            .and_then(|value| value["status"].as_i64()),
        Some(200)
    );
    assert_eq!(
        app.http.response_tab,
        dawsha_desktop::app::http::ResponseSection::Headers
    );
    assert!(app.http.response_raw);
    let first: serde_json::Value = serde_json::from_str(&app.http.editor.text())
        .expect("request tab should retain valid request data");
    assert_eq!(first["url"], "https://example.test/edited");
}

#[test]
fn closing_a_dirty_request_waits_for_named_discard_confirmation() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"API","requests":{
            "request-1":{"id":"request-1","name":"Request","method":"GET","url":"https://example.test","kind":"http"}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestUrl(
            "https://example.test/edited".to_owned(),
        )),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::CloseRequest("request-1".to_owned())),
    );

    assert_eq!(app.http.open_requests, vec!["request-1"]);
    assert!(matches!(
        app.http.discard_confirmation,
        Some(dawsha_desktop::app::http::HttpDiscardAction::Close(_))
    ));
}

#[test]
fn switching_workspace_keeps_unsaved_edits_without_a_question() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"API","requests":{
            "request-1":{"id":"request-1","name":"List orders","method":"GET","url":"https://example.test","kind":"http"}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestName("Edited order list".to_owned())),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SwitchWorkspace(Some("C:\\work\\shop".to_owned()))),
    );

    assert!(app.http.discard_confirmation.is_none());
    assert_eq!(app.http.owner.as_deref(), Some("C:\\work\\shop"));
    assert!(app.http.workspace.is_none());
}
