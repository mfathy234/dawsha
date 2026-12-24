//! Handles what a language server sends: diagnostics, progress and its requests to the client.

use crate::host_state::{emit_all, lock, root_name, Core, Emit, Entry, HostEvent, MAX_DIAGNOSTICS};
use crate::rpc::Incoming;
use crate::text::{normalize_uri, root_uri};
use serde_json::{json, Value};
use std::path::Path;

fn progress_token(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Applies one `$/progress` message to the server's progress list, keeping the first-seen order.
fn apply_progress(core: &mut Core, params: &Value) {
    let token = progress_token(params.get("token").unwrap_or(&Value::Null));
    let kind = params
        .pointer("/value/kind")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let title = params
        .pointer("/value/title")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let message = params
        .pointer("/value/message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match kind {
        "begin" => {
            core.saw_progress = true;
            let text = [title, message]
                .iter()
                .filter(|part| !part.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(": ");
            let text = if text.is_empty() {
                "Loading".to_string()
            } else {
                text
            };
            set_progress(core, token, text);
        }
        "end" => core.progress.retain(|(key, _)| *key != token),
        "report" if !message.is_empty() => {
            if let Some((_, previous)) =
                core.progress.iter().find(|(key, _)| *key == token).cloned()
            {
                let head = previous.split(": ").next().unwrap_or_default().to_string();
                set_progress(core, token, format!("{head}: {message}"));
            }
        }
        _ => {}
    }
}

fn set_progress(core: &mut Core, token: String, text: String) {
    match core.progress.iter_mut().find(|(key, _)| *key == token) {
        Some(slot) => slot.1 = text,
        None => core.progress.push((token, text)),
    }
}

/// The reply to a request the server sends the client.
fn answer(root: &Path, method: &str, params: &Value) -> Value {
    match method {
        "workspace/configuration" => {
            let count = params
                .get("items")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            Value::Array(vec![Value::Null; count])
        }
        "workspace/workspaceFolders" => json!([{ "uri": root_uri(root), "name": root_name(root) }]),
        "workspace/applyEdit" => json!({ "applied": false }),
        "window/showDocument" => json!({ "success": false }),
        _ => Value::Null,
    }
}

/// Handles one message from the server: diagnostics and progress update the state, and requests get their answer.
pub fn on_incoming(emit: &Emit, entry: &Entry, root: &Path, incoming: Incoming) -> Value {
    match incoming {
        Incoming::Request { method, params, .. } => answer(root, &method, &params),
        Incoming::Notification { method, params } => {
            match method.as_str() {
                "textDocument/publishDiagnostics" => {
                    let uri = params
                        .get("uri")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let diagnostics: Vec<Value> = params
                        .get("diagnostics")
                        .and_then(Value::as_array)
                        .map(|items| items.iter().take(MAX_DIAGNOSTICS).cloned().collect())
                        .unwrap_or_default();
                    let event = {
                        let core = lock(&entry.core);
                        core.docs
                            .get(&normalize_uri(uri))
                            .map(|doc| HostEvent::Diagnostics {
                                key: core.spec.id.clone(),
                                uri: doc.uri.clone(),
                                diagnostics,
                            })
                    };
                    emit_all(emit, event.into_iter().collect());
                }
                "$/progress" => {
                    let effects = {
                        let mut core = lock(&entry.core);
                        apply_progress(&mut core, &params);
                        core.update_loading()
                    };
                    emit_all(emit, effects.0);
                }
                _ => {}
            }
            Value::Null
        }
    }
}
