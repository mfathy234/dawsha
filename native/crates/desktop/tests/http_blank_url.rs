//! Covers the HTTP send guard for an empty address.

use dawsha_desktop::app::{http::HttpMsg, update, App, Msg};
use serde_json::json;

#[test]
fn sending_a_blank_url_does_not_start_a_request() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(json!({
        "collections":[{"id":"collection-1","name":"API","requests":{
            "request-1":{"id":"request-1","name":"Empty","method":"GET","url":""}
        }}]
    }));
    app.http.collection_id = Some("collection-1".to_owned());
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SelectRequest("request-1".to_owned())),
    );

    let _task = update(&mut app, Msg::Http(HttpMsg::Send));

    assert!(!app.http.sending);
    assert!(app
        .http
        .error
        .as_deref()
        .is_some_and(|message| message.contains("URL")));
}
