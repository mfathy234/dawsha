//! Restores local values and removes credentials before shared workspace writes.

use crate::{load_machine_state, save_machine_state, MachineCipher, SecretProvider};
use serde_json::{Map, Value};
use std::path::Path;

/// Saves shared files while storing values in encrypted machine state and secrets through the provider.
pub fn save_workspace_with_secrets(
    root: &Path,
    workspace: &Value,
    machine_file: &Path,
    cipher: &dyn MachineCipher,
    provider: &dyn SecretProvider,
) -> Result<(), String> {
    let mut values = Map::new();
    for (scope, variables) in variable_scopes(workspace) {
        let mut scoped = Map::new();
        for variable in variables {
            let (Some(key), Some(value)) = (
                variable.get("key").and_then(Value::as_str),
                variable.get("currentValue").and_then(Value::as_str),
            ) else {
                continue;
            };
            if variable.get("type").and_then(Value::as_str) == Some("secret") {
                provider.set(scope, key, value)?;
            } else {
                scoped.insert(key.to_owned(), Value::String(value.to_owned()));
            }
        }
        values.insert(scope.to_owned(), Value::Object(scoped));
    }
    save_machine_state(
        machine_file,
        &Value::Object(Map::from_iter([(
            String::from("values"),
            Value::Object(values),
        )])),
        cipher,
    )?;
    let mut shared = workspace.clone();
    protect_request_values(
        &mut shared,
        &collect_secrets(workspace, provider)?,
        provider,
    )?;
    crate::save_workspace(root, &shared)
}

/// Loads workspace files and restores current values from encrypted state and the secret provider.
pub fn load_workspace_with_secrets(
    root: &Path,
    machine_file: &Path,
    cipher: &dyn MachineCipher,
    provider: &dyn SecretProvider,
) -> Result<Value, String> {
    let mut workspace = crate::load_workspace(root)?;
    let state = load_machine_state(machine_file, cipher)?;
    if let Some(globals) = workspace.get_mut("globals") {
        restore_scope(globals, "globals", &state, provider)?;
    }
    if let Some(environments) = workspace
        .get_mut("environments")
        .and_then(Value::as_array_mut)
    {
        for environment in environments {
            let Some(scope) = environment
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned)
            else {
                continue;
            };
            if let Some(variables) = environment.get_mut("variables") {
                restore_scope(variables, &scope, &state, provider)?;
            }
        }
    }
    Ok(workspace)
}

fn restore_scope(
    variables: &mut Value,
    scope: &str,
    state: &Value,
    provider: &dyn SecretProvider,
) -> Result<(), String> {
    if let Some(rows) = variables.as_array_mut() {
        for variable in rows {
            let Some(key) = variable
                .get("key")
                .and_then(Value::as_str)
                .map(str::to_owned)
            else {
                continue;
            };
            let secret = variable.get("type").and_then(Value::as_str) == Some("secret");
            let value = if secret {
                provider.get(scope, &key)?
            } else {
                state
                    .get("values")
                    .and_then(|item| item.get(scope))
                    .and_then(|item| item.get(&key))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| {
                        variable
                            .get("sharedValue")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    })
            };
            variable["currentValue"] = Value::String(value.unwrap_or_default());
            if secret {
                variable["sharedValue"] = Value::String(String::new());
            }
        }
    }
    Ok(())
}

fn variable_scopes(workspace: &Value) -> Vec<(&str, Vec<&Value>)> {
    let mut result = vec![(
        "globals",
        workspace
            .get("globals")
            .and_then(Value::as_array)
            .map(|rows| rows.iter().collect())
            .unwrap_or_default(),
    )];
    if let Some(environments) = workspace.get("environments").and_then(Value::as_array) {
        for item in environments {
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                result.push((
                    id,
                    item.get("variables")
                        .and_then(Value::as_array)
                        .map(|rows| rows.iter().collect())
                        .unwrap_or_default(),
                ));
            }
        }
    }
    result
}

fn collect_secrets(
    workspace: &Value,
    provider: &dyn SecretProvider,
) -> Result<Vec<(String, String)>, String> {
    let mut result = Vec::new();
    for (scope, variables) in variable_scopes(workspace) {
        for variable in variables
            .iter()
            .filter(|item| item.get("type").and_then(Value::as_str) == Some("secret"))
        {
            if let Some(key) = variable.get("key").and_then(Value::as_str) {
                let value = variable
                    .get("currentValue")
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
                    .or(provider.get(scope, key)?);
                if let Some(value) = value {
                    result.push((value, format!("{scope}:{key}")));
                }
            }
        }
    }
    Ok(result)
}

fn protect_request_values(
    workspace: &mut Value,
    secrets: &[(String, String)],
    provider: &dyn SecretProvider,
) -> Result<(), String> {
    if let Some(collections) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
    {
        for collection in collections {
            let id = collection
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("collection")
                .to_owned();
            protect_value(collection, "", &id, secrets, provider)?;
            if let Some(requests) = collection
                .get_mut("requests")
                .and_then(Value::as_object_mut)
            {
                for (request_id, request) in requests {
                    protect_value(request, "", request_id, secrets, provider)?;
                }
            }
        }
    }
    Ok(())
}

fn protect_value(
    value: &mut Value,
    field: &str,
    request_id: &str,
    secrets: &[(String, String)],
    provider: &dyn SecretProvider,
) -> Result<(), String> {
    if let Some(text) = value.as_str() {
        if field == "url" {
            *value = Value::String(protect_query(text, request_id, provider)?);
            return Ok(());
        }
        if let Some((_, key)) = secrets
            .iter()
            .find(|(secret, _)| secret == text && secret.chars().count() >= 6)
        {
            *value = Value::String(format!("{{{{{key}}}}}"));
            return Ok(());
        }
        if sensitive(field) && !text.is_empty() && !text.starts_with("{{") {
            let key = format!("request_{request_id}_{field}");
            provider.set("globals", &key, text)?;
            *value = Value::String(format!("{{{{globals:{key}}}}}"));
        }
    } else if let Some(object) = value.as_object_mut() {
        if let (Some(name), Some(text)) = (
            object.get("key").and_then(Value::as_str).map(str::to_owned),
            object
                .get("value")
                .and_then(Value::as_str)
                .map(str::to_owned),
        ) {
            if sensitive(&name) && !text.is_empty() && !text.starts_with("{{") {
                let secret_key = format!("request_{request_id}_{name}");
                provider.set("globals", &secret_key, text.trim_start_matches("Bearer "))?;
                let replacement = if text
                    .get(..7)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Bearer "))
                {
                    format!("Bearer {{{{globals:{secret_key}}}}}")
                } else {
                    format!("{{{{globals:{secret_key}}}}}")
                };
                object.insert("value".to_owned(), Value::String(replacement));
            }
        }
        for (key, item) in object {
            protect_value(item, key, request_id, secrets, provider)?;
        }
    } else if let Some(items) = value.as_array_mut() {
        for item in items {
            protect_value(item, field, request_id, secrets, provider)?;
        }
    }
    Ok(())
}

fn protect_query(
    url: &str,
    request_id: &str,
    provider: &dyn SecretProvider,
) -> Result<String, String> {
    let Some((base, query)) = url.split_once('?') else {
        return Ok(url.to_owned());
    };
    let (query, fragment) = query
        .split_once('#')
        .map_or((query, ""), |(query, fragment)| (query, fragment));
    let mut output = Vec::new();
    for pair in query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            output.push(pair.to_owned());
            continue;
        };
        if sensitive(key) && !value.is_empty() && !value.starts_with("{{") {
            let secret_key = format!("request_{request_id}_{key}");
            provider.set("globals", &secret_key, value)?;
            output.push(format!("{key}={{{{globals:{secret_key}}}}}"));
        } else {
            output.push(pair.to_owned());
        }
    }
    let suffix = if fragment.is_empty() {
        String::new()
    } else {
        format!("#{fragment}")
    };
    Ok(format!("{base}?{}{suffix}", output.join("&")))
}
fn sensitive(field: &str) -> bool {
    let key = field.to_ascii_lowercase();
    [
        "token",
        "secret",
        "password",
        "passwd",
        "api-key",
        "api_key",
        "apikey",
        "authorization",
        "credential",
        "private-key",
        "private_key",
    ]
    .iter()
    .any(|needle| key.contains(needle))
}
