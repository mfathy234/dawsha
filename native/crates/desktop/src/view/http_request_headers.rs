//! The Headers section: the request's own rows, then the ones added by Dawsha.

use super::request_tables::{head_row, read_row, section_head, table, Table, SLIM};
use crate::app::http::HttpState;
use crate::app::Msg;
use crate::ui::{http_kit, Ink, Look};
use iced::widget::column;
use iced::Element;
use serde_json::Value;

/// The headers Dawsha adds by itself for this request: name, value and where it comes from.
pub(super) fn auto_headers(request: &Value) -> Vec<(&'static str, String, &'static str)> {
    let mut rows = vec![
        ("User-Agent", "{{userAgent}}".to_owned(), "auto"),
        ("Accept-Encoding", "gzip, deflate, br".to_owned(), "auto"),
        ("Host", "<calculated>".to_owned(), "auto"),
    ];
    let body = &request["body"];
    let content_type = match body["type"].as_str() {
        Some("raw") => Some(match body["language"].as_str().unwrap_or("json") {
            "json" => "application/json",
            "javascript" => "application/javascript",
            "html" => "text/html",
            "xml" => "application/xml",
            _ => "text/plain",
        }),
        Some("graphql") => Some("application/json"),
        Some("urlencoded") => Some("application/x-www-form-urlencoded"),
        Some("form") => Some("multipart/form-data; boundary=<calculated>"),
        Some("binary") => Some("application/octet-stream"),
        _ => None,
    };
    if let Some(content_type) = content_type {
        rows.push(("Content-Type", content_type.to_owned(), "from Body"));
    }
    let auth = &request["auth"];
    match auth["type"].as_str() {
        Some("bearer") => {
            let token = auth["token"].as_str().unwrap_or("");
            let shown = if token.starts_with("{{") && token.ends_with("}}") {
                token.to_owned()
            } else {
                "••••••".to_owned()
            };
            rows.push((
                "Authorization",
                format!("Bearer {shown}"),
                "from Authorization",
            ));
        }
        Some("basic") => rows.push((
            "Authorization",
            "Basic <calculated>".to_owned(),
            "from Authorization",
        )),
        Some("inherit") => rows.push((
            "Authorization",
            "from the collection".to_owned(),
            "from Authorization",
        )),
        _ => {}
    }
    rows
}

/// The Headers section: the request's own rows, then the ones added by Dawsha.
pub(super) fn headers<'a>(state: &'a HttpState, look: &Look, width: f32) -> Element<'a, Msg> {
    let slim = width < SLIM;
    let source = state.section_editor.text();
    let request = serde_json::from_str::<Value>(&state.editor.text()).unwrap_or(Value::Null);
    let mut added = column![http_kit::ruled(
        look,
        head_row(look, ["Key", "Value", "Source"])
    )];
    for (key, value, from) in auto_headers(&request) {
        added = added.push(http_kit::spaced(read_row(
            look,
            [key.to_owned(), value, from.to_owned()],
            Ink::Text2,
        )));
    }
    column![
        table(state, look, &source, Table::Headers, slim),
        section_head(look, "Added by Dawsha", None),
        added
    ]
    .into()
}
