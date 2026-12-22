//! Covers the HTTP workspace section navigation and request filtering state.

use dawsha_desktop::app::{
    http::{HttpMsg, HttpPage},
    update, App, Msg,
};

#[test]
fn workspace_navigation_and_search_update_without_loading_files() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );

    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::Navigate(HttpPage::Environments)),
    );
    assert_eq!(app.http.page, HttpPage::Environments);

    let _task = update(&mut app, Msg::Http(HttpMsg::Navigate(HttpPage::Mocks)));
    assert_eq!(app.http.page, HttpPage::Mocks);

    let _task = update(&mut app, Msg::Http(HttpMsg::Navigate(HttpPage::History)));
    assert_eq!(app.http.page, HttpPage::History);

    let _task = update(&mut app, Msg::Http(HttpMsg::Search("users".to_owned())));
    assert_eq!(app.http.search, "users");

    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::ToggleRequestMenu(Some("request-1".to_owned()))),
    );
    assert_eq!(app.http.request_menu.as_deref(), Some("request-1"));

    app.http.request_id = Some("request-1".to_owned());
    app.http.editor = iced::widget::text_editor::Content::with_text(
        r#"{"method":"GET","url":"http://localhost/"}"#,
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::Sent(Ok(
            serde_json::json!({"status":200,"timeMs":12,"size":4}),
        ))),
    );
    assert_eq!(app.http.history.len(), 1);
    assert_eq!(app.http.history[0]["status"], 200);
    assert_eq!(app.http.history[0]["requestId"], "request-1");
    assert!(app.http.history[0].get("request").is_none());
}

#[test]
fn collection_row_action_creates_a_request_inside_its_collection() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(serde_json::json!({
        "collections":[{"id":"collection-1","name":"Shop API","order":[],"requests":{},"folders":{}}]
    }));
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectCollectionAndAddRequest(
            "collection-1".to_owned(),
        )),
    );
    assert_eq!(app.http.collection_id.as_deref(), Some("collection-1"));
    assert!(app.http.request_is_new);
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}
