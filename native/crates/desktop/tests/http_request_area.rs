//! Covers request tabs and the editable request header in the native window.

use dawsha_desktop::app::{http::HttpMsg, update, App, Msg};
use iced::keyboard::{key::Physical, Event, Key, Location, Modifiers};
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
            modifiers: Modifiers::CTRL,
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
            modifiers: Modifiers::CTRL,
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
fn long_request_tab_strip_remains_reachable_in_the_window() {
    let mut requests = serde_json::Map::new();
    let mut open = Vec::new();
    for index in 0..48 {
        let id = format!("request-{index}");
        open.push(id.clone());
        requests.insert(id.clone(), json!({"id":id,"name":format!("Request {index}"),"method":"GET","url":"https://example.test","kind":"http"}));
    }
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({"collections":[{"id":"c","name":"API","requests":requests}]}));
    app.http.collection_id = Some("c".to_owned());
    app.http.open_requests = open;
    app.http.request_id = Some("request-0".to_owned());
    app.http.request_tab_id = Some("request-0".to_owned());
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
fn switching_workspace_with_unsaved_edits_waits_for_confirmation() {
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

    assert_eq!(
        app.http.workspace.as_ref().map(|_| "loaded"),
        Some("loaded")
    );
    assert!(matches!(
        app.http.discard_confirmation,
        Some(dawsha_desktop::app::http::HttpDiscardAction::SwitchWorkspace(Some(_)))
    ));
}

#[test]
fn unsaved_request_draft_is_an_open_tab_and_survives_request_activation() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"API","requests":{
            "request-1":{"id":"request-1","name":"Saved","method":"GET","url":"https://example.test/saved","kind":"http"}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );
    let _task = update(&mut app, Msg::Http(HttpMsg::AddRequest));
    let draft_id = app
        .http
        .request_tab_id
        .clone()
        .expect("draft tab gets an id");
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestUrl(
            "https://example.test/draft".to_owned(),
        )),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::ActivateRequest("request-1".to_owned())),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::ActivateRequest(draft_id.clone())),
    );

    assert_eq!(app.http.request_tab_id.as_deref(), Some(draft_id.as_str()));
    assert!(app.http.request_is_new);
    assert_eq!(app.http.request_url, "https://example.test/draft");
    assert!(app.http.request_is_dirty);
}

#[test]
fn selecting_a_collection_opens_its_first_request_in_collection_order() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"API","order":["request-b","request-a"],"folders":{},"requests":{
            "request-a":{"id":"request-a","name":"Alpha","method":"GET","url":"https://example.test/a"},
            "request-b":{"id":"request-b","name":"Beta","method":"POST","url":"https://example.test/b"}
        }}]
    }));

    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectCollection("collection-1".to_owned())),
    );

    assert_eq!(app.http.request_id.as_deref(), Some("request-b"));
}

#[test]
fn request_from_an_expanded_other_collection_selects_its_owner() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[
            {"id":"collection-1","name":"API one","order":["request-1"],"folders":{},"requests":{"request-1":{"id":"request-1","name":"One","method":"GET","url":"https://example.test/one"}}},
            {"id":"collection-2","name":"API two","order":["request-2"],"folders":{},"requests":{"request-2":{"id":"request-2","name":"Two","method":"POST","url":"https://example.test/two"}}}
        ]
    }));
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectCollection("collection-1".to_owned())),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::ToggleCollection("collection-2".to_owned())),
    );
    assert!(app
        .http
        .expanded_collections
        .iter()
        .any(|id| id == "collection-2"));
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequestInCollection(
            "collection-2".to_owned(),
            "request-2".to_owned(),
        )),
    );

    assert_eq!(app.http.collection_id.as_deref(), Some("collection-2"));
    assert_eq!(app.http.request_id.as_deref(), Some("request-2"));
}
