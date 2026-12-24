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
    let mut normalized = workspace.clone();
    normalize_secret_variables(&mut normalized);
    let mut values = Map::new();
    for (scope, variables) in variable_scopes(&normalized) {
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
    // History, tabs and cookies live in the same file and are kept.
    let mut state = load_machine_state(machine_file, cipher)?;
    state["values"] = Value::Object(values);
    state["activeEnvironmentId"] = workspace["activeEnvironmentId"].clone();
    save_machine_state(machine_file, &state, cipher)?;
    let collected = collect_secrets(&normalized, provider)?;
    protect_request_values(&mut normalized, &collected, provider)?;
    crate::save_workspace(root, &normalized)
}

fn normalize_secret_variables(workspace: &mut Value) {
    if let Some(globals) = workspace.get_mut("globals") {
        normalize_variable_scope(globals);
    }
    if let Some(environments) = workspace
        .get_mut("environments")
        .and_then(Value::as_array_mut)
    {
        for environment in environments {
            if let Some(variables) = environment.get_mut("variables") {
                normalize_variable_scope(variables);
            }
        }
    }
}

fn normalize_variable_scope(variables: &mut Value) {
    if let Some(rows) = variables.as_array_mut() {
        for variable in rows {
            let key = variable
                .get("key")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if sensitive(key) {
                variable["type"] = Value::String("secret".to_owned());
                if variable
                    .get("currentValue")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty)
                {
                    variable["currentValue"] = variable
                        .get("sharedValue")
                        .cloned()
                        .unwrap_or(Value::String(String::new()));
                }
                variable["sharedValue"] = Value::String(String::new());
            }
        }
    }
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
    if let Some(active) = state["activeEnvironmentId"].as_str() {
        if crate::resolve::by_id(&workspace, "environments", Some(active)).is_some() {
            workspace["activeEnvironmentId"] = Value::String(active.to_owned());
        }
    }
    let mut stored = Map::new();
    stored_references(&workspace["collections"], provider, &mut stored)?;
    workspace["storedSecrets"] = Value::Object(stored);
    workspace["trustedScripts"] = state["trusted"].clone();
    Ok(workspace)
}

/// Records on this computer that the person trusts the scripts behind `entry`.
pub fn save_script_trust(
    machine_file: &Path,
    cipher: &dyn MachineCipher,
    entry: &str,
) -> Result<(), String> {
    let mut state = load_machine_state(machine_file, cipher)?;
    crate::add_trust(&mut state["trusted"], entry);
    save_machine_state(machine_file, &state, cipher)
}

/// The `{{globals:name}}` references that saving left in place of literal credentials.
fn stored_references(
    value: &Value,
    provider: &dyn SecretProvider,
    found: &mut Map<String, Value>,
) -> Result<(), String> {
    match value {
        Value::String(text) => {
            for part in text.split("{{globals:").skip(1) {
                let Some((key, _)) = part.split_once("}}") else {
                    continue;
                };
                if let Some(secret) = provider.get("globals", key)? {
                    found.insert(format!("globals:{key}"), Value::String(secret));
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                stored_references(item, provider, found)?;
            }
        }
        Value::Object(items) => {
            for item in items.values() {
                stored_references(item, provider, found)?;
            }
        }
        _ => {}
    }
    Ok(())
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
            let requests = collection
                .as_object_mut()
                .and_then(|object| object.remove("requests"));
            protect_value(collection, "", &id, secrets, provider)?;
            if let Some(Value::Object(requests)) = requests {
                let mut protected = Map::new();
                for (request_id, request) in requests {
                    let mut request = request;
                    protect_value(&mut request, "", &request_id, secrets, provider)?;
                    protected.insert(request_id, request);
                }
                if let Some(object) = collection.as_object_mut() {
                    object.insert("requests".to_owned(), Value::Object(protected));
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
        if field == "text" || field == "body" || field == "variables" {
            if let Ok(mut parsed) = serde_json::from_str::<Value>(text) {
                let original = parsed.clone();
                protect_value(&mut parsed, "", request_id, secrets, provider)?;
                if parsed != original {
                    *value = Value::String(
                        serde_json::to_string(&parsed)
                            .map_err(|_| "A request body could not be encoded.".to_owned())?,
                    );
                }
                return Ok(());
            }
        }
        if field == "url" {
            *value = Value::String(protect_url(text, request_id, provider)?);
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
                let authorization = name.eq_ignore_ascii_case("authorization");
                let (scheme, credential) = if authorization {
                    text.split_once(char::is_whitespace)
                        .map(|(scheme, credential)| (Some(scheme), credential.trim()))
                        .unwrap_or((None, text.as_str()))
                } else {
                    (None, text.as_str())
                };
                let bearer = authorization
                    && scheme.is_some_and(|scheme| scheme.eq_ignore_ascii_case("bearer"));
                let bearer = bearer
                    || (!authorization
                        && text
                            .chars()
                            .take(7)
                            .collect::<String>()
                            .eq_ignore_ascii_case("Bearer "));
                let token = if bearer {
                    if authorization {
                        credential.to_owned()
                    } else {
                        text.chars().skip(7).collect::<String>()
                    }
                } else {
                    credential.to_owned()
                };
                provider.set("globals", &secret_key, &token)?;
                let replacement = scheme.map_or_else(
                    || format!("{{{{globals:{secret_key}}}}}"),
                    |scheme| format!("{scheme} {{{{globals:{secret_key}}}}}"),
                );
                object.insert("value".to_owned(), Value::String(replacement));
            }
        }
        if object.get("type").and_then(Value::as_str) == Some("apikey") {
            if let Some(text) = object
                .get("value")
                .and_then(Value::as_str)
                .map(str::to_owned)
            {
                if !text.is_empty() && !text.starts_with("{{") {
                    let secret_key = format!("request_{request_id}_apiKey");
                    provider.set("globals", &secret_key, &text)?;
                    object.insert(
                        "value".to_owned(),
                        Value::String(format!("{{{{globals:{secret_key}}}}}")),
                    );
                }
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

fn protect_url(
    url: &str,
    request_id: &str,
    provider: &dyn SecretProvider,
) -> Result<String, String> {
    let query_safe = protect_query(url, request_id, provider)?;
    let Some((scheme, remainder)) = query_safe.split_once("://") else {
        return Ok(query_safe);
    };
    let mut authority = String::new();
    let mut suffix = String::new();
    let mut in_suffix = false;
    for character in remainder.chars() {
        if !in_suffix && matches!(character, '/' | '?' | '#') {
            in_suffix = true;
        }
        if in_suffix {
            suffix.push(character);
        } else {
            authority.push(character);
        }
    }
    let Some((userinfo, host)) = authority.rsplit_once('@') else {
        return Ok(query_safe);
    };
    let Some((user, password)) = userinfo.split_once(':') else {
        return Ok(query_safe);
    };
    if password.is_empty() || password.starts_with("{{") {
        return Ok(query_safe);
    }
    let key = format!("request_{request_id}_password");
    provider.set("globals", &key, password)?;
    Ok(format!(
        "{scheme}://{user}:{{{{globals:{key}}}}}@{host}{suffix}"
    ))
}

/// Whether a value under this name is kept in the secret store.
pub fn sensitive(field: &str) -> bool {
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
        "privatekey",
        "accesskey",
    ]
    .iter()
    .any(|needle| key.contains(needle))
}
