//! Selects requests and validates the request editor contents.

use super::http::HttpState;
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
        state.editor = text_editor::Content::new();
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
        state.editor = text_editor::Content::new();
        state.script_editor = text_editor::Content::new();
    }
}

/// Loads one request into the JSON editor.
pub(super) fn select_request(state: &mut HttpState, id: &str) {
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
    select_script(state);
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
    serde_json::from_str(&state.editor.text())
        .map_err(|_| "The request editor must contain valid JSON.".to_owned())
}
