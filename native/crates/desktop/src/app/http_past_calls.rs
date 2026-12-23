//! A past call turned back into a request: to open as a new one, or to copy as cURL.

use super::super::HttpState;
use crate::app::http_view_data::Snippet;
use serde_json::{json, Value};

/// The request a past call stands for: the saved one when it still exists, else what was sent.
pub fn request_from_history(state: &HttpState, entry: &Value) -> Value {
    let saved = entry["collectionId"]
        .as_str()
        .zip(entry["requestId"].as_str())
        .and_then(|(collection, request)| {
            state.workspace.as_ref()?["collections"]
                .as_array()?
                .iter()
                .find(|item| item["id"] == collection)?["requests"]
                .get(request)
                .cloned()
        });
    if let Some(mut saved) = saved {
        saved["id"] = json!("draft");
        return saved;
    }
    let sent = &entry["response"]["sent"];
    let text = |value: &Value, other: &Value| {
        value
            .as_str()
            .or_else(|| other.as_str())
            .unwrap_or("")
            .to_owned()
    };
    let url = text(&sent["url"], &entry["url"]);
    let named = text(&sent["method"], &entry["method"]);
    let method = if super::super::quick::METHODS.contains(&named.as_str()) {
        named
    } else {
        "GET".to_owned()
    };
    let headers: Vec<Value> = sent["headers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| {
            json!({"key": row["key"], "value": row["value"], "enabled": row["enabled"] != false})
        })
        .collect();
    let body = match sent["bodyPreview"].as_str() {
        Some(preview) if !preview.is_empty() => {
            json!({"type": "raw", "language": "text", "text": preview})
        }
        _ => json!({"type": "none"}),
    };
    json!({"id": "draft", "name": url, "method": method, "url": url, "params": [],
        "headers": headers, "auth": {"type": "inherit"}, "body": body, "settings": {}})
}

/// The call as a curl command. Its secrets are always dots, as History keeps them.
pub fn curl_of(state: &HttpState, entry: &Value) -> Option<String> {
    if !entry["response"]["sent"].is_object() {
        return None;
    }
    let request = request_from_history(state, entry);
    let workspace = state.workspace.as_ref()?;
    Snippet {
        request: &request,
        workspace,
        collection: entry["collectionId"].as_str(),
        environment: None,
        language: "curl",
        secrets: false,
    }
    .text()
    .ok()
}
