//! Covers machine-file open tabs restored into the HTTP window.

use dawsha_desktop::app::{
    http::{HttpLayout, HttpMsg, RequestSection, ResponseSection},
    update, App, Msg,
};
use serde_json::json;

#[test]
fn saved_machine_tabs_restore_active_edits_and_response_view() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    let tabs = json!({
        "tabs":[{
            "id":"request-1",
            "collectionId":"collection-1",
            "isNew":false,
            "editorText":"{\"id\":\"request-1\",\"name\":\"Edited\",\"method\":\"GET\",\"url\":\"https://example.test/edited\"}",
            "section":"headers",
            "sectionText":"[]",
            "scriptText":"",
            "scriptPhase":false,
            "response":{"status":201},
            "responseSection":"headers",
            "responseRaw":true,
            "dirty":true
        }],
        "activeId":"request-1"
    });
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::Loaded(Ok((
            json!({"collections":[{"id":"collection-1","name":"API","order":["request-1"],"folders":{},"requests":{"request-1":{"id":"request-1","name":"Saved","method":"GET","url":"https://example.test/saved"}}}]}),
            vec![],
            vec![],
            HttpLayout::Side,
            false,
            tabs,
        )))),
    );

    assert_eq!(app.http.request_url, "https://example.test/edited");
    assert_eq!(app.http.request_tab, RequestSection::Headers);
    assert_eq!(app.http.response_tab, ResponseSection::Headers);
    assert!(app.http.request_is_dirty);
    assert!(app.http.response_raw);
    assert_eq!(
        app.http
            .response
            .as_ref()
            .and_then(|value| value["status"].as_i64()),
        Some(201)
    );
}
