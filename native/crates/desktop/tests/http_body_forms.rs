//! Covers request editing behavior through the native window.

use dawsha_desktop::app::{http::HttpMsg, update, App, Msg};
use serde_json::json;

#[test]
fn body_picker_confines_a_real_arabic_file_with_a_windows_safe_path(
) -> Result<(), Box<dyn std::error::Error>> {
    let base = std::env::temp_dir().join(format!("dawsha-http-picker-{}", std::process::id()));
    let root = base.join("workspace with spaces");
    let outside = base.join("outside");
    std::fs::create_dir_all(&root)?;
    std::fs::create_dir_all(&outside)?;
    let body = root.join("ملف payload.bin");
    let escape = outside.join("outside.bin");
    std::fs::write(&body, b"harmless test body")?;
    std::fs::write(&escape, b"outside")?;
    let selected = dawsha_desktop::app::http::confine_file(&root, &body)?;
    assert!(selected.contains("ملف payload.bin"));
    assert!(dawsha_desktop::app::http::confine_file(&root, &escape).is_err());
    assert!(dawsha_desktop::app::http::confine_file(&root, &root.join("missing.bin")).is_err());
    std::fs::remove_dir_all(base)?;
    Ok(())
}

#[test]
fn body_json_format_and_request_settings_forms_are_window_reachable() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(
        json!({"collections":[{"id":"c","requests":{"r":{"id":"r","name":"Create","method":"POST","url":"https://example.test/items","params":[],"pathVariables":[],"headers":[],"body":{"type":"raw","language":"json","text":"{\"name\":\"shop\",\"count\":1}"},"auth":{"type":"none"},"settings":{"timeoutMs":12000,"followRedirects":true,"maxRedirects":4}}}}]}),
    );
    app.http.collection_id = Some("c".to_owned());
    let _task = update(&mut app, Msg::Http(HttpMsg::SelectRequest("r".to_owned())));
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestSection(
            dawsha_desktop::app::http::RequestSection::Body,
        )),
    );
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_view);
    let _task = update(&mut app, Msg::Http(HttpMsg::FormatJsonBody));
    let body = serde_json::from_str::<serde_json::Value>(&app.http.section_editor.text())
        .unwrap_or_default();
    assert!(body["text"]
        .as_str()
        .is_some_and(|text| text.contains("\n  ")));
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestSection(
            dawsha_desktop::app::http::RequestSection::Settings,
        )),
    );
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    assert!(app.http.section_editor.text().contains("maxRedirects"));
}

#[test]
fn multiline_body_edit_updates_request_and_binary_picker_is_window_reachable() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(
        json!({"collections":[{"id":"c","requests":{"r":{"id":"r","name":"Upload","method":"POST","url":"https://example.test/upload","params":[],"headers":[],"body":{"type":"raw","language":"json","text":"{}"},"auth":{"type":"none"},"settings":{}}}}]}),
    );
    app.http.collection_id = Some("c".to_owned());
    let _task = update(&mut app, Msg::Http(HttpMsg::SelectRequest("r".to_owned())));
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestSection(
            dawsha_desktop::app::http::RequestSection::Body,
        )),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetBodyText("{\"name\":\"تم\"}".to_owned())),
    );
    let body = serde_json::from_str::<serde_json::Value>(&app.http.section_editor.text())
        .unwrap_or_default();
    assert_eq!(body["text"], "{\"name\":\"تم\"}");
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetSectionData(
            "{\"type\":\"binary\",\"file\":\"\"}".to_owned(),
        )),
    );
    let tab_id = app.http.request_tab_id.clone().unwrap_or_default();
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::BodyFilePicked(
            tab_id,
            Ok(Some("C:\\work\\demo-shop\\payload.bin".to_owned())),
        )),
    );
    let body = serde_json::from_str::<serde_json::Value>(&app.http.section_editor.text())
        .unwrap_or_default();
    assert_eq!(body["file"], "C:\\work\\demo-shop\\payload.bin");
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_view);
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestSection(
            dawsha_desktop::app::http::RequestSection::Authorization,
        )),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetSectionData(
            "{\"type\":\"oauth2\",\"grant\":\"password\",\"tokenUrl\":\"https://example.test/token\",\"tokenVariable\":\"access_token\"}".to_owned(),
        )),
    );
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    assert!(app.http.section_editor.text().contains("oauth2"));
    drop(_view);
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetRequestSection(
            dawsha_desktop::app::http::RequestSection::Body,
        )),
    );
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::SetSectionData(
            "{\"type\":\"form\",\"fields\":[{\"key\":\"photo\",\"value\":\"\",\"type\":\"file\",\"enabled\":true}]}".to_owned(),
        )),
    );
    let tab_id = app.http.request_tab_id.clone().unwrap_or_default();
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::FormFilePicked(
            tab_id,
            0,
            Ok(Some("C:\\work\\demo-shop\\photo.png".to_owned())),
        )),
    );
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    let body = serde_json::from_str::<serde_json::Value>(&app.http.section_editor.text())
        .unwrap_or_default();
    assert_eq!(body["fields"][0]["value"], "C:\\work\\demo-shop\\photo.png");
}
