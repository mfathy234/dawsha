//! Turns a saved request into what goes on the wire: variables, inherited auth, path variables
//! and the secrets that must never be shown again.

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// A request with its variables filled in, and the values that must be masked wherever it shows.
pub struct Resolved {
    /// The request as it is sent.
    pub request: Value,
    /// Secret values found in the scopes, the auth settings and the literal request.
    pub secrets: Vec<String>,
    /// Whether a secret variable or an auth method is part of the request.
    pub uses_secret: bool,
}

const MASK: &str = "\u{2022}\u{2022}\u{2022}\u{2022}";
const MIN_MASK_LENGTH: usize = 6;
const EXPANSION_MAX: usize = 4 * 1024 * 1024;

/// Fills `request` from globals, collection, environment and `overrides`, later scopes winning.
pub fn resolve_request(
    request: &Value,
    workspace: &Value,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
    overrides: &BTreeMap<String, String>,
) -> Resolved {
    let collection = by_id(workspace, "collections", collection_id);
    let environment = by_id(workspace, "environments", environment_id);
    let mut values = current_values(workspace.get("globals"));
    values.extend(collection_values(
        collection.and_then(|item| item.get("variables")),
    ));
    values.extend(current_values(
        environment.and_then(|item| item.get("variables")),
    ));
    values.extend(overrides.clone());
    let mut secret_names = BTreeSet::new();
    track_secret_names(&mut secret_names, workspace.get("globals"));
    for row in rows(collection.and_then(|item| item.get("variables"))) {
        secret_names.remove(text(row, "key"));
    }
    track_secret_names(
        &mut secret_names,
        environment.and_then(|item| item.get("variables")),
    );
    for name in overrides.keys() {
        secret_names.remove(name.as_str());
    }
    if let Some(stored) = workspace.get("storedSecrets").and_then(Value::as_object) {
        for (name, value) in stored {
            if let Some(value) = value.as_str() {
                values.insert(name.clone(), value.to_owned());
                secret_names.insert(name.clone());
            }
        }
    }
    let mut request = request.clone();
    let inherits = request["auth"]["type"].as_str() == Some("inherit");
    if inherits {
        request["auth"] = inherited_auth(collection, text(&request, "id"));
    }
    let mut uses_secret = false;
    let mut resolved = map_strings(&request, &mut |source| {
        replace(source, &values, &secret_names, &mut uses_secret)
    });
    fill_path_variables(&mut resolved);
    let mut secrets: Vec<String> = Vec::new();
    for scope in [
        workspace.get("globals"),
        environment.and_then(|item| item.get("variables")),
    ] {
        for row in rows(scope).filter(|row| row["type"].as_str() == Some("secret")) {
            secrets.push(env_value(row).to_owned());
        }
    }
    if let Some(stored) = workspace.get("storedSecrets").and_then(Value::as_object) {
        secrets.extend(stored.values().filter_map(Value::as_str).map(str::to_owned));
    }
    secrets.extend(request_secrets(&resolved));
    secrets.retain(|secret| !secret.is_empty());
    secrets.sort();
    secrets.dedup();
    let authenticated = !matches!(resolved["auth"]["type"].as_str(), None | Some("none"));
    Resolved {
        request: resolved,
        secrets,
        uses_secret: uses_secret || authenticated,
    }
}

/// The literal credentials a request carries: auth fields, sensitive names and URL passwords.
pub fn request_secrets(request: &Value) -> Vec<String> {
    let mut secrets = Vec::new();
    let auth = &request["auth"];
    for key in [
        "token",
        "password",
        "secretKey",
        "clientSecret",
        "sessionToken",
        "accessKey",
        "value",
    ] {
        secrets.push(text(auth, key).to_owned());
    }
    if auth["type"].as_str() == Some("basic") {
        secrets.push(basic_value(text(auth, "username"), text(auth, "password")));
    }
    let url = text(request, "url");
    if let Ok(parsed) = url::Url::parse(url) {
        if let Some(password) = parsed.password() {
            let password = percent_decode(password);
            secrets.push(basic_value(&percent_decode(parsed.username()), &password));
            secrets.push(password);
        }
    }
    if let Some((_, query)) = url.split_once('?') {
        let query = query.split('#').next().unwrap_or("");
        for (key, value) in query.split('&').filter_map(|pair| pair.split_once('=')) {
            if secret_name(key) {
                secrets.push(value.to_owned());
                secrets.push(percent_decode(value));
            }
        }
    }
    for row in enabled(request.get("headers")) {
        let key = text(row, "key").to_ascii_lowercase();
        let value = text(row, "value");
        if key == "authorization" || key == "proxy-authorization" {
            let credential = value
                .split_once(char::is_whitespace)
                .map_or(value, |(_, rest)| rest.trim_start());
            secrets.push(credential.to_owned());
        }
        if secret_name(&key) {
            secrets.push(value.to_owned());
        }
        if key == "cookie" {
            secrets.extend(value.split(';').map(|pair| {
                pair.split_once('=')
                    .map_or(pair, |(_, value)| value)
                    .trim()
                    .to_owned()
            }));
        }
    }
    let body = &request["body"];
    for scope in [
        request.get("params"),
        request.get("pathVariables"),
        body.get("fields"),
    ] {
        for row in enabled(scope).filter(|row| secret_name(text(row, "key"))) {
            secrets.push(text(row, "value").to_owned());
        }
    }
    let json_text = match body["type"].as_str() {
        Some("raw") => text(body, "text"),
        Some("graphql") => text(body, "variables"),
        _ => "",
    };
    if let Ok(parsed) = serde_json::from_str::<Value>(json_text) {
        json_secrets(&parsed, &mut secrets);
    }
    // Placeholders are names, not values.
    secrets.retain(|secret| !secret.is_empty() && !secret.starts_with("{{"));
    secrets
}

fn json_secrets(value: &Value, secrets: &mut Vec<String>) {
    match value {
        Value::Object(items) => {
            for (key, item) in items {
                match item.as_str() {
                    Some(text) if secret_name(key) => secrets.push(text.to_owned()),
                    _ => json_secrets(item, secrets),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| json_secrets(item, secrets)),
        _ => {}
    }
}

/// Whether a variable, header or field name says that it holds a credential.
pub fn secret_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let sensitive = [
        "token",
        "secret",
        "password",
        "passwd",
        "api-key",
        "api_key",
        "apikey",
        "authorization",
        "cookie",
        "credential",
        "private-key",
        "private_key",
        "privatekey",
        "accesskey",
    ]
    .iter()
    .any(|needle| name.contains(needle));
    let timing = ["expires", "expiry", "token_type", "tokentype", "tokenurl"]
        .iter()
        .any(|needle| name.contains(needle));
    sensitive && !timing
}

/// Masks whole-token appearances of each secret in every string of `value`.
pub fn mask_secrets(value: &Value, secrets: &[String]) -> Value {
    let variants = secret_variants(secrets);
    if variants.is_empty() {
        return value.clone();
    }
    map_strings(value, &mut |source| mask_with(source, &variants))
}

/// `mask_secrets` for one piece of text.
pub fn mask_text(source: &str, secrets: &[String]) -> String {
    mask_with(source, &secret_variants(secrets))
}

fn secret_variants(secrets: &[String]) -> Vec<String> {
    let mut found = BTreeSet::new();
    for secret in secrets
        .iter()
        .filter(|secret| secret.chars().count() >= MIN_MASK_LENGTH)
    {
        let quoted = serde_json::to_string(secret).unwrap_or_default();
        let form: String = url::form_urlencoded::byte_serialize(secret.as_bytes()).collect();
        for variant in [
            secret.clone(),
            quoted
                .get(1..quoted.len().saturating_sub(1))
                .unwrap_or("")
                .to_owned(),
            encode_component(secret),
            form,
        ] {
            found.insert(lower_escapes(&variant));
            found.insert(variant);
        }
    }
    let mut variants: Vec<String> = found.into_iter().filter(|item| !item.is_empty()).collect();
    variants.sort_by_key(|item| std::cmp::Reverse(item.len()));
    variants
}

fn lower_escapes(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        output.push(c);
        if c == '%' {
            output.extend(chars.by_ref().take(2).map(|c| c.to_ascii_lowercase()));
        }
    }
    output
}

fn mask_with(source: &str, variants: &[String]) -> String {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for variant in variants {
        let word_start = variant.starts_with(|c: char| c.is_ascii_alphanumeric());
        let word_end = variant.ends_with(|c: char| c.is_ascii_alphanumeric());
        for (at, _) in source.match_indices(variant.as_str()) {
            let end = at + variant.len();
            let before = source[..at].chars().next_back();
            let after = source[end..].chars().next();
            let joined = word_start && before.is_some_and(|c| c.is_ascii_alphanumeric())
                || word_end && after.is_some_and(|c| c.is_ascii_alphanumeric());
            if !joined && !ranges.iter().any(|(from, to)| at < *to && end > *from) {
                ranges.push((at, end));
            }
        }
    }
    if ranges.is_empty() {
        return source.to_owned();
    }
    ranges.sort_unstable();
    let mut output = String::with_capacity(source.len());
    let mut cursor = 0;
    for (from, to) in ranges {
        output.push_str(&source[cursor..from]);
        output.push_str(MASK);
        cursor = to;
    }
    output.push_str(&source[cursor..]);
    output
}

fn inherited_auth(collection: Option<&Value>, request_id: &str) -> Value {
    let Some(collection) = collection else {
        return json!({"type":"none"});
    };
    let own = collection
        .get("auth")
        .cloned()
        .unwrap_or_else(|| json!({"type":"none"}));
    let mut seen = BTreeSet::new();
    folder_auth(
        collection,
        &collection["order"],
        &own,
        request_id,
        &mut seen,
    )
    .unwrap_or(own)
}

fn folder_auth(
    collection: &Value,
    order: &Value,
    auth: &Value,
    request_id: &str,
    seen: &mut BTreeSet<String>,
) -> Option<Value> {
    for id in order.as_array()?.iter().filter_map(Value::as_str) {
        if id == request_id {
            return Some(auth.clone());
        }
        let Some(folder) = collection["folders"].get(id) else {
            continue;
        };
        if !seen.insert(id.to_owned()) {
            continue;
        }
        let next = match folder["auth"]["type"].as_str() {
            None | Some("inherit") => auth,
            Some(_) => &folder["auth"],
        };
        if let Some(found) = folder_auth(collection, &folder["order"], next, request_id, seen) {
            return Some(found);
        }
    }
    None
}

fn replace(
    source: &str,
    values: &BTreeMap<String, String>,
    secret_names: &BTreeSet<String>,
    uses_secret: &mut bool,
) -> String {
    let mut output = source.to_owned();
    for _ in 0..10 {
        if !output.contains("{{") {
            break;
        }
        let mut next = String::new();
        let mut rest = output.as_str();
        while let Some(start) = rest.find("{{") {
            let after = &rest[start + 2..];
            // A name holds no braces, so the innermost pair of an outer `{{` is filled first.
            let length = after.find(['{', '}']).unwrap_or(after.len());
            let name = after[..length].trim();
            if name.is_empty() || !after[length..].starts_with("}}") {
                next.push_str(&rest[..start + 1]);
                rest = &rest[start + 1..];
                continue;
            }
            next.push_str(&rest[..start]);
            let whole = &rest[start..start + 2 + length + 2];
            if let Some(value) = crate::variables::dynamic_value(name) {
                next.push_str(&value);
            } else if let Some(value) = values.get(name) {
                *uses_secret |= secret_names.contains(name);
                next.push_str(value);
            } else {
                next.push_str(whole);
            }
            rest = &after[length + 2..];
            // A runaway expansion stops here; the send then fails on its size.
            if next.len() > EXPANSION_MAX {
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

fn fill_path_variables(request: &mut Value) {
    let mut url = text(request, "url").to_owned();
    for row in enabled(request.get("pathVariables")) {
        let key = text(row, "key");
        if key.is_empty() {
            continue;
        }
        let marker = format!(":{key}");
        let value = encode_component(text(row, "value"));
        let mut output = String::new();
        let mut rest = url.as_str();
        while let Some(at) = rest.find(&marker) {
            let after = &rest[at + marker.len()..];
            output.push_str(&rest[..at]);
            if after.is_empty() || after.starts_with(['/', '?', '#']) {
                output.push_str(&value);
            } else {
                output.push_str(&marker);
            }
            rest = after;
        }
        output.push_str(rest);
        url = output;
    }
    if request.get("url").is_some() {
        request["url"] = Value::String(url);
    }
}

/// JavaScript's `encodeURIComponent`.
pub(crate) fn encode_component(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = (bytes[at] == b'%')
            .then(|| value.get(at + 1..at + 3))
            .flatten()
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match hex {
            Some(byte) => {
                output.push(byte);
                at += 3;
            }
            None => {
                output.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&output).into_owned()
}

pub(crate) fn basic_value(username: &str, password: &str) -> String {
    crate::auth::base64(format!("{username}:{password}").as_bytes())
}

fn map_strings(value: &Value, replace: &mut dyn FnMut(&str) -> String) -> Value {
    match value {
        Value::String(text) => Value::String(replace(text)),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| map_strings(item, replace))
                .collect(),
        ),
        Value::Object(items) => Value::Object(
            items
                .iter()
                .map(|(key, item)| (key.clone(), map_strings(item, replace)))
                .collect::<Map<_, _>>(),
        ),
        other => other.clone(),
    }
}

pub(crate) fn by_id<'a>(workspace: &'a Value, list: &str, id: Option<&str>) -> Option<&'a Value> {
    let id = id?;
    workspace
        .get(list)?
        .as_array()?
        .iter()
        .find(|item| item["id"].as_str() == Some(id))
}

pub(crate) fn rows(value: Option<&Value>) -> impl Iterator<Item = &Value> {
    enabled(value)
}

fn enabled(value: Option<&Value>) -> impl Iterator<Item = &Value> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|row| row.get("enabled").and_then(Value::as_bool) != Some(false))
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The current value of an environment or global row, or its shared one.
pub(crate) fn env_value(row: &Value) -> &str {
    row["currentValue"]
        .as_str()
        .filter(|value| !value.is_empty())
        .or_else(|| row["sharedValue"].as_str())
        .unwrap_or("")
}

/// Enabled environment or global rows as name and value.
pub(crate) fn current_values(value: Option<&Value>) -> BTreeMap<String, String> {
    rows(value)
        .map(|row| (text(row, "key").to_owned(), env_value(row).to_owned()))
        .collect()
}

/// Enabled collection rows as name and value.
pub(crate) fn collection_values(value: Option<&Value>) -> BTreeMap<String, String> {
    rows(value)
        .map(|row| (text(row, "key").to_owned(), text(row, "value").to_owned()))
        .collect()
}

fn track_secret_names(names: &mut BTreeSet<String>, value: Option<&Value>) {
    for row in rows(value) {
        let name = text(row, "key").to_owned();
        if row["type"].as_str() == Some("secret") {
            names.insert(name);
        } else {
            names.remove(&name);
        }
    }
}
