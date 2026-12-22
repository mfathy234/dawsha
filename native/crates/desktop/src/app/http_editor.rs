//! Selects requests and validates the request editor contents.

use super::http::{HttpState, RequestSection};
use iced::widget::text_editor;
use serde_json::Value;

/// Returns ids and workspace data for the current selection.
pub(super) fn selected(state: &HttpState) -> Option<(&Value, &str, &str)> {
    Some((
        state.workspace.as_ref()?,
        state.collection_id.as_deref()?,
        state.request_id.as_deref()?,
    ))
}

/// Selects the first request in the selected collection, when one exists.
pub(super) fn select_first_request(state: &mut HttpState) {
    let Some(collection) = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
            })
        })
    else {
        state.request_id = None;
        state.request_is_new = true;
        state.request_name = "New request".to_owned();
        state.request_url.clear();
        state.request_method = "GET".to_owned();
        state.request_kind = "http".to_owned();
        state.header_count = 0;
        state.response = None;
        state.editor = text_editor::Content::with_text(
            r#"{"id":"draft","name":"New request","method":"GET","url":"","params":[],"headers":[],"auth":{"type":"inherit"},"body":{"type":"none","raw":""},"settings":{}}"#,
        );
        state.request_tab = RequestSection::Params;
        select_section(state);
        state.script_editor = text_editor::Content::new();
        return;
    };
    let id = collection
        .get("requests")
        .and_then(Value::as_object)
        .and_then(|items| items.keys().next())
        .cloned();
    if let Some(id) = id {
        select_request(state, &id);
    } else {
        state.request_id = None;
        state.request_is_new = true;
        state.request_name = "New request".to_owned();
        state.request_url.clear();
        state.request_method = "GET".to_owned();
        state.request_kind = "http".to_owned();
        state.header_count = 0;
        state.response = None;
        state.editor = text_editor::Content::with_text(
            r#"{"id":"draft","name":"New request","method":"GET","url":"","params":[],"headers":[],"auth":{"type":"inherit"},"body":{"type":"none","raw":""},"settings":{}}"#,
        );
        state.request_tab = RequestSection::Params;
        select_section(state);
        state.script_editor = text_editor::Content::new();
    }
}

/// Loads one request into the JSON editor.
pub(super) fn select_request(state: &mut HttpState, id: &str) {
    state.request_is_new = false;
    state.request_id = Some(id.to_owned());
    let request = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
            })
        })
        .and_then(|collection| collection.get("requests"))
        .and_then(|items| items.get(id));
    state.editor = text_editor::Content::with_text(
        &request.map_or_else(|| "{}".to_owned(), |value| value.to_string()),
    );
    if let Some(request) = request {
        state.header_count = request
            .get("headers")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        state.request_name = request
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("New request")
            .to_owned();
        state.request_url = request
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        state.request_method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("GET")
            .to_owned();
        state.request_kind = request
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("http")
            .to_owned();
    } else {
        state.request_name = "New request".to_owned();
        state.request_url.clear();
        state.request_method = "GET".to_owned();
        state.request_kind = "http".to_owned();
    }
    if !state.open_requests.iter().any(|open| open == id) {
        state.open_requests.push(id.to_owned());
    }
    state.request_tab = RequestSection::Params;
    select_section(state);
    select_script(state);
}

/// Loads the selected request section into its editor.
pub(super) fn select_section(state: &mut HttpState) {
    let Ok(request) = serde_json::from_str::<Value>(&state.editor.text()) else {
        state.section_editor = text_editor::Content::new();
        return;
    };
    let section = match state.request_tab {
        RequestSection::Params => serde_json::json!({
            "params": request.get("params").cloned().unwrap_or_else(|| serde_json::json!([])),
            "pathVariables": request.get("pathVariables").cloned().unwrap_or_else(|| serde_json::json!([]))
        }),
        RequestSection::Authorization => request.get("auth").cloned().unwrap_or(Value::Null),
        RequestSection::Headers => request
            .get("headers")
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
        RequestSection::Body => request.get("body").cloned().unwrap_or(Value::Null),
        RequestSection::Scripts => request
            .get("scripts")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({})),
        RequestSection::Settings => request
            .get("settings")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({})),
        RequestSection::History => Value::Null,
    };
    state.section_editor = text_editor::Content::with_text(&section.to_string());
    if state.request_tab == RequestSection::Headers {
        state.header_count = section.as_array().map_or(0, Vec::len);
    }
}

/// Loads the active script phase into the JavaScript editor.
pub(super) fn select_script(state: &mut HttpState) {
    let key = if state.script_phase {
        "preRequest"
    } else {
        "postResponse"
    };
    let script = selected_request(state)
        .and_then(|request| request.get("scripts"))
        .and_then(|scripts| scripts.get(key))
        .and_then(Value::as_str)
        .unwrap_or("");
    state.script_editor = text_editor::Content::with_text(script);
}

fn selected_request(state: &HttpState) -> Option<&Value> {
    state
        .workspace
        .as_ref()?
        .get("collections")?
        .as_array()?
        .iter()
        .find(|collection| {
            collection.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
        })?
        .get("requests")?
        .get(state.request_id.as_deref()?)
}

/// Parses the edited request and reports invalid JSON with a user-facing message.
pub(super) fn edited_request(state: &HttpState) -> Result<Value, String> {
    let mut request = serde_json::from_str(&state.editor.text())
        .map_err(|_| "The request editor must contain valid JSON.".to_owned())?;
    if state.request_tab == RequestSection::History {
        return Ok(request);
    }
    if state.request_tab == RequestSection::Scripts {
        let key = if state.script_phase {
            "preRequest"
        } else {
            "postResponse"
        };
        request["scripts"][key] = Value::String(state.script_editor.text());
        return Ok(request);
    }
    let section = serde_json::from_str::<Value>(&state.section_editor.text())
        .map_err(|_| "The request section must contain valid JSON.".to_owned())?;
    match state.request_tab {
        RequestSection::Params => {
            request["params"] = section
                .get("params")
                .cloned()
                .unwrap_or_else(|| serde_json::json!([]));
            request["pathVariables"] = section
                .get("pathVariables")
                .cloned()
                .unwrap_or_else(|| serde_json::json!([]));
        }
        RequestSection::Authorization => request["auth"] = section,
        RequestSection::Headers => request["headers"] = section,
        RequestSection::Body => request["body"] = section,
        RequestSection::Settings => request["settings"] = section,
        RequestSection::Scripts | RequestSection::History => {}
    }
    Ok(request)
}
