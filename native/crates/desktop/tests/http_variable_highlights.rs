//! Covers request editing behavior through the native window.

use dawsha_desktop::app::{http::HttpMsg, update, App, Msg};
use serde_json::json;
#[test]
fn variable_url_with_arabic_text_renders_in_the_editable_address_field() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({"collections":[{"id":"c","name":"واجهة","requests":{
        "r":{"id":"r","name":"طلب","method":"GET","url":"{{baseUrl}}/المتجر","kind":"http"}
    }}]}));
    app.http.collection_id = Some("c".to_owned());
    let _task = update(&mut app, Msg::Http(HttpMsg::SelectRequest("r".to_owned())));
    assert_eq!(app.http.request_url, "{{baseUrl}}/المتجر");
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn variable_url_highlights_resolved_and_missing_names_around_arabic_text() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "globals":[{"key":"baseUrl","value":"https://example.test","enabled":true}],
        "activeEnvironmentId":"env",
        "environments":[{"id":"env","variables":[{"key":"token","value":"secret","enabled":true}]}],
        "collections":[{"id":"c","requests":{"r":{"id":"r","name":"GET shop","method":"GET","url":"{{baseUrl}}/المتجر/{{missing}}/{{token}}","kind":"http"}}}]
    }));
    app.http.collection_id = Some("c".to_owned());
    let _task = update(&mut app, Msg::Http(HttpMsg::SelectRequest("r".to_owned())));
    let parts = dawsha_desktop::ui::http_field::variable_parts(
        &app.http.request_url,
        &app.http.known_variables,
    );
    let expected: Vec<(String, Option<bool>)> = vec![
        ("{{baseUrl}}".to_owned(), Some(true)),
        ("/المتجر/".to_owned(), None),
        ("{{missing}}".to_owned(), Some(false)),
        ("/".to_owned(), None),
        ("{{token}}".to_owned(), Some(true)),
    ];
    assert_eq!(parts, expected);
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}
