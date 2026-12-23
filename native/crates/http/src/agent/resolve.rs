//! What an agent's request is filled and masked with: the shared resolver, plus everything an agent must never see.

use super::secrets::{literal_secrets, secret_variable_name};
use serde_json::Value;
use std::collections::BTreeMap;

pub use crate::resolve::Resolved;

/// The items of a list field, or none.
pub(super) fn rows<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// A text field, or "".
pub(super) fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

pub(super) fn enabled(value: &Value) -> bool {
    value.get("enabled").and_then(Value::as_bool) != Some(false)
}

pub(super) fn by_id<'a>(workspace: &'a Value, list: &str, id: Option<&str>) -> Option<&'a Value> {
    let id = id?;
    rows(workspace, list).find(|item| text(item, "id") == id)
}

fn current(row: &Value) -> &str {
    let value = text(row, "currentValue");
    if value.is_empty() {
        text(row, "sharedValue")
    } else {
        value
    }
}

/// Every secret value kept in the workspace, in all environments.
pub(super) fn workspace_secrets(workspace: &Value) -> Vec<String> {
    rows(workspace, "globals")
        .chain(rows(workspace, "environments").flat_map(|env| rows(env, "variables")))
        .filter(|row| text(row, "type") == "secret")
        .map(|row| current(row).to_string())
        .chain(
            workspace["storedSecrets"]
                .as_object()
                .into_iter()
                .flat_map(|stored| stored.values())
                .filter_map(Value::as_str)
                .map(str::to_owned),
        )
        .filter(|value| !value.is_empty())
        .collect()
}

/// Fills `{{name}}` and `:name` in the request as a send from the window would, and hides more.
pub fn resolve(
    request: &Value,
    workspace: &Value,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
    overrides: &BTreeMap<String, String>,
) -> Resolved {
    let mut resolved =
        crate::resolve_request(request, workspace, collection_id, environment_id, overrides);
    let collection = by_id(workspace, "collections", collection_id);
    for row in collection.into_iter().flat_map(|c| rows(c, "variables")) {
        if secret_variable_name(text(row, "key")) {
            resolved.secrets.push(text(row, "value").to_string());
        }
    }
    resolved.secrets.extend(
        overrides
            .iter()
            .filter(|(key, _)| secret_variable_name(key))
            .map(|(_, value)| value.clone()),
    );
    let literal = literal_secrets(&resolved.request);
    resolved.secrets.extend(literal);
    resolved.secrets.retain(|value| !value.is_empty());
    resolved
}
