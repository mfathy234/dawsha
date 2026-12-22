//! Fills variables into an agent's request and finds what in it is secret, as Electron's `resolveRequest` and
//! `sanitizeRequest` do. [`resolve`] is the one place variables are filled for the tools.

use super::secrets::{literal_secrets, secret_variable_name};
use crate::variables::dynamic_value;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A request with its variables filled in.
pub struct Resolved {
    pub request: Value,
    pub secrets: Vec<String>,
    pub uses_secret: bool,
}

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

fn inherited_auth(collection: &Value, request_id: &str) -> Value {
    fn visit(
        collection: &Value,
        order: &Value,
        auth: &Value,
        request_id: &str,
        seen: &mut BTreeSet<String>,
    ) -> Option<Value> {
        for id in order
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if id == request_id {
                return Some(auth.clone());
            }
            let Some(folder) = collection
                .get("folders")
                .and_then(|folders| folders.get(id))
            else {
                continue;
            };
            if !seen.insert(id.to_string()) {
                continue;
            }
            let own = &folder["auth"];
            let next = if own.is_null() || text(own, "type") == "inherit" {
                auth
            } else {
                own
            };
            if let Some(found) = visit(collection, &folder["order"], next, request_id, seen) {
                return Some(found);
            }
        }
        None
    }
    let auth = &collection["auth"];
    visit(
        collection,
        &collection["order"],
        auth,
        request_id,
        &mut BTreeSet::new(),
    )
    .unwrap_or_else(|| auth.clone())
}

struct Scope {
    values: BTreeMap<String, String>,
    secret: BTreeSet<String>,
}

impl Scope {
    fn fill(&self, input: &str, used_secret: &mut bool) -> String {
        let mut output = input.to_string();
        for _ in 0..10 {
            let mut next = String::new();
            let mut rest = output.as_str();
            while let Some(start) = rest.find("{{") {
                let after = &rest[start + 2..];
                let close = after.find(['{', '}']);
                let Some(end) = close.filter(|end| after[*end..].starts_with("}}")) else {
                    next.push_str(&rest[..start + 1]);
                    rest = &rest[start + 1..];
                    continue;
                };
                let key = after[..end].trim();
                next.push_str(&rest[..start]);
                if let Some(value) = dynamic_value(key) {
                    next.push_str(&value);
                } else if let Some(value) = self.values.get(key) {
                    *used_secret |= self.secret.contains(key);
                    next.push_str(value);
                } else {
                    next.push_str(&rest[start..start + 2 + end + 2]);
                }
                rest = &after[end + 2..];
                // A runaway expansion stops here; the send then fails on its size.
                if next.len() > 4 * 1024 * 1024 {
                    break;
                }
            }
            next.push_str(rest);
            if next == output {
                break;
            }
            output = next;
        }
        output
    }

    fn walk(&self, value: &Value, used_secret: &mut bool) -> Value {
        match value {
            Value::String(text) => Value::String(self.fill(text, used_secret)),
            Value::Array(items) => items.iter().map(|i| self.walk(i, used_secret)).collect(),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, item)| (key.clone(), self.walk(item, used_secret)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

/// Every secret value kept in the workspace, in all environments.
pub(super) fn workspace_secrets(workspace: &Value) -> Vec<String> {
    rows(workspace, "globals")
        .chain(rows(workspace, "environments").flat_map(|env| rows(env, "variables")))
        .filter(|row| text(row, "type") == "secret")
        .map(|row| current(row).to_string())
        .filter(|value| !value.is_empty())
        .collect()
}

/// Fills `{{name}}` and `:name` in the request: overrides beat the environment, which beats the collection, then globals.
pub fn resolve(
    request: &Value,
    workspace: &Value,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
    overrides: &BTreeMap<String, String>,
) -> Resolved {
    let collection = by_id(workspace, "collections", collection_id);
    let environment = by_id(workspace, "environments", environment_id);
    let mut scope = Scope {
        values: BTreeMap::new(),
        secret: BTreeSet::new(),
    };
    let globals = rows(workspace, "globals").filter(|row| enabled(row));
    for row in globals {
        let key = text(row, "key").to_string();
        if text(row, "type") == "secret" {
            scope.secret.insert(key.clone());
        }
        scope.values.insert(key, current(row).to_string());
    }
    for row in collection.into_iter().flat_map(|c| rows(c, "variables")) {
        scope.secret.remove(text(row, "key"));
        if enabled(row) {
            let key = text(row, "key").to_string();
            scope.values.insert(key, text(row, "value").to_string());
        }
    }
    for row in environment
        .into_iter()
        .flat_map(|e| rows(e, "variables"))
        .filter(|row| enabled(row))
    {
        let key = text(row, "key").to_string();
        if text(row, "type") == "secret" {
            scope.secret.insert(key.clone());
        } else {
            scope.secret.remove(&key);
        }
        scope.values.insert(key, current(row).to_string());
    }
    for (key, value) in overrides {
        scope.secret.remove(key);
        scope.values.insert(key.clone(), value.clone());
    }
    let mut input = request.clone();
    if let Some(collection) = collection {
        if text(&request["auth"], "type") == "inherit" {
            input["auth"] = inherited_auth(collection, text(request, "id"));
        }
    }
    let mut used = false;
    let mut resolved = scope.walk(&input, &mut used);
    let mut url = text(&resolved, "url").to_string();
    for row in rows(&resolved, "pathVariables").filter(|row| enabled(row)) {
        url = path_variable(&url, text(row, "key"), text(row, "value"));
    }
    resolved["url"] = Value::String(url);

    let mut secrets: Vec<String> = rows(workspace, "globals")
        .chain(environment.into_iter().flat_map(|e| rows(e, "variables")))
        .filter(|row| text(row, "type") == "secret")
        .map(|row| current(row).to_string())
        .collect();
    for row in collection.into_iter().flat_map(|c| rows(c, "variables")) {
        if secret_variable_name(text(row, "key")) {
            secrets.push(text(row, "value").to_string());
        }
    }
    secrets.extend(
        overrides
            .iter()
            .filter(|(key, _)| secret_variable_name(key))
            .map(|(_, value)| value.clone()),
    );
    secrets.extend(literal_secrets(&resolved));
    secrets.retain(|value| !value.is_empty());
    let auth_type = text(&resolved["auth"], "type");
    let uses_secret = used || !matches!(auth_type, "" | "none");
    Resolved {
        request: resolved,
        secrets,
        uses_secret,
    }
}

fn path_variable(url: &str, key: &str, value: &str) -> String {
    if key.is_empty() {
        return url.to_string();
    }
    let needle = format!(":{key}");
    let encoded: String = url::form_urlencoded::byte_serialize(value.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    let mut output = String::new();
    let mut rest = url;
    while let Some(at) = rest.find(&needle) {
        let after = &rest[at + needle.len()..];
        output.push_str(&rest[..at]);
        if after.is_empty() || after.starts_with(['/', '?', '#']) {
            output.push_str(&encoded);
        } else {
            output.push_str(&needle);
        }
        rest = after;
    }
    output.push_str(rest);
    output
}
