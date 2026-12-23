//! Puts variables in place of the credentials written into something imported.

use crate::import::text;
use crate::{parse_curl, secret_name};
use serde_json::Value;
use std::collections::BTreeMap;

/// Values taken out of a document, by the variable name left in their place.
pub type MovedSecrets = BTreeMap<String, String>;

const AUTH_FIELDS: [&str; 7] = [
    "token",
    "password",
    "value",
    "clientSecret",
    "accessKey",
    "secretKey",
    "sessionToken",
];

fn reference(value: &str) -> bool {
    value.is_empty()
        || value
            .strip_prefix("{{")
            .and_then(|rest| rest.strip_suffix("}}"))
            .is_some_and(|name| !name.is_empty() && !name.contains(['{', '}']))
}

pub(crate) fn move_secret(key: &str, value: &str, secrets: &mut MovedSecrets) -> String {
    if reference(value) {
        return value.to_owned();
    }
    let mut base: String = key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if base.is_empty() {
        base = "secret".into();
    }
    let mut name = base.clone();
    let mut suffix = 2;
    while secrets.get(&name).is_some_and(|old| old != value) {
        name = format!("{base}_{suffix}");
        suffix += 1;
    }
    secrets.insert(name.clone(), value.to_owned());
    format!("{{{{{name}}}}}")
}

pub(crate) fn sanitize_auth(auth: &mut Value, secrets: &mut MovedSecrets) {
    for key in AUTH_FIELDS {
        if let Some(value) = auth[key].as_str().map(str::to_owned) {
            let name = if key == "value" {
                auth["key"].as_str().unwrap_or("apiKey").to_owned()
            } else {
                key.to_owned()
            };
            auth[key] = Value::String(move_secret(&name, &value, secrets));
        }
    }
}

pub(crate) fn sanitize_pairs(rows: &mut Value, secrets: &mut MovedSecrets) {
    for row in rows.as_array_mut().into_iter().flatten() {
        let key = text(row, "key").to_owned();
        let value = text(row, "value").to_owned();
        if key.eq_ignore_ascii_case("authorization") {
            row["value"] = Value::String(match value.split_once(char::is_whitespace) {
                Some((scheme, rest)) => {
                    let name = if scheme.eq_ignore_ascii_case("bearer") {
                        "token"
                    } else {
                        "authorization"
                    };
                    format!("{scheme} {}", move_secret(name, rest.trim_start(), secrets))
                }
                None => move_secret("authorization", &value, secrets),
            });
        } else if secret_name(&key) {
            row["value"] = Value::String(move_secret(&key, &value, secrets));
        }
    }
}

fn sanitize_url(url: &str, secrets: &mut MovedSecrets) -> String {
    let mut out = match url.split_once('?') {
        Some((base, rest)) => {
            let (query, fragment) = rest.find('#').map_or((rest, ""), |at| rest.split_at(at));
            let pairs: Vec<String> = query
                .split('&')
                .map(|pair| match pair.split_once('=') {
                    Some((key, value)) if secret_name(key) => {
                        let decoded = url::form_urlencoded::parse(
                            format!("v={}", value.replace('+', "%2B")).as_bytes(),
                        )
                        .next()
                        .map_or_else(String::new, |(_, value)| value.into_owned());
                        format!("{key}={}", move_secret(key, &decoded, secrets))
                    }
                    _ => pair.to_owned(),
                })
                .collect();
            format!("{base}?{}{fragment}", pairs.join("&"))
        }
        None => url.to_owned(),
    };
    if let Some(start) = out.find("//").map(|at| at + 2) {
        let authority_end = out[start..]
            .find(['/', '?', '#'])
            .map_or(out.len(), |at| start + at);
        let found = out[start..authority_end]
            .rfind('@')
            .and_then(|at| out[start..start + at].split_once(':').map(|p| (at, p)))
            .map(|(at, (user, password))| (at, user.to_owned(), password.to_owned()));
        if let Some((at, user, password)) = found {
            if !password.is_empty() {
                let moved = move_secret("password", &password, secrets);
                out.replace_range(start..start + at, &format!("{user}:{moved}"));
            }
        }
    }
    out
}

fn sanitize_json(value: &mut Value, secrets: &mut MovedSecrets) {
    match value {
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| sanitize_json(item, secrets)),
        Value::Object(items) => {
            for (key, item) in items {
                match item.as_str().map(str::to_owned) {
                    Some(text) if secret_name(key) => {
                        *item = Value::String(move_secret(key, &text, secrets));
                    }
                    _ => sanitize_json(item, secrets),
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn sanitize_json_text(body: &mut Value, field: &str, secrets: &mut MovedSecrets) {
    let Ok(original) = serde_json::from_str::<Value>(text(body, field)) else {
        return;
    };
    let mut clean = original.clone();
    sanitize_json(&mut clean, secrets);
    if clean != original {
        body[field] = Value::String(clean.to_string());
    }
}

/// Puts a variable in place of every credential written into a request.
pub fn sanitize_request(request: &mut Value, secrets: &mut MovedSecrets) {
    if request["auth"].is_object() {
        sanitize_auth(&mut request["auth"], secrets);
    }
    for field in ["headers", "params", "pathVariables"] {
        if request[field].is_array() {
            sanitize_pairs(&mut request[field], secrets);
        }
    }
    if let Some(url) = request["url"].as_str().map(str::to_owned) {
        request["url"] = Value::String(sanitize_url(&url, secrets));
    }
    let body = &mut request["body"];
    match body["type"].as_str() {
        Some("form" | "urlencoded") => sanitize_pairs(&mut body["fields"], secrets),
        Some("raw") => sanitize_json_text(body, "text", secrets),
        Some("graphql") => sanitize_json_text(body, "variables", secrets),
        _ => {}
    }
}

/// A pasted or loaded cURL command as a request, with every credential moved out of it.
pub fn import_curl(input: &str, allow_files: bool) -> Result<(Value, MovedSecrets), String> {
    let parsed = parse_curl(input, allow_files).map_err(|message| {
        // The parser quotes a malformed header, which may hold a credential.
        if message.starts_with("Invalid curl header") {
            "Invalid curl header.".to_owned()
        } else {
            message
        }
    })?;
    let mut request = parsed.request;
    let mut secrets = parsed.secrets;
    sanitize_request(&mut request, &mut secrets);
    Ok((request, secrets))
}
