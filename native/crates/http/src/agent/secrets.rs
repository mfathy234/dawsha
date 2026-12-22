//! What in a request is secret by its place or its variable's name, as Electron's `sanitizeRequest` decides.

use super::resolve::{enabled, rows, text};
use serde_json::Value;

/// Electron's rule for a variable whose name says it holds a secret.
pub(super) fn secret_variable_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    has(&[
        "token",
        "secret",
        "password",
        "apikey",
        "api_key",
        "api-key",
        "authorization",
        "cookie",
    ]) && !has(&["expires", "tokentype", "token_type", "token-type"])
}

fn secret_field_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "token",
        "secret",
        "password",
        "passwd",
        "apikey",
        "api_key",
        "api-key",
        "authorization",
        "credential",
        "privatekey",
        "private_key",
        "private-key",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

fn base64(input: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::new();
    for chunk in input.chunks(3) {
        let mut bits = [0_u8; 3];
        bits[..chunk.len()].copy_from_slice(chunk);
        let n = u32::from_be_bytes([0, bits[0], bits[1], bits[2]]);
        for i in 0..4 {
            if i <= chunk.len() {
                output.push(char::from(TABLE[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                output.push('=');
            }
        }
    }
    output
}

fn decoded(text: &str) -> String {
    let pair = format!("v={}", text.replace('+', "%2B").replace('&', "%26"));
    url::form_urlencoded::parse(pair.as_bytes())
        .next()
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default()
}

fn json_secrets(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| json_secrets(item, found)),
        Value::Object(map) => {
            for (key, item) in map {
                match item.as_str() {
                    Some(text) if secret_field_name(key) => found.push(text.to_string()),
                    _ => json_secrets(item, found),
                }
            }
        }
        _ => {}
    }
}

/// Values written straight into the request that are credentials by their place or name.
pub(super) fn literal_secrets(request: &Value) -> Vec<String> {
    let mut found = Vec::new();
    let auth = &request["auth"];
    for key in [
        "token",
        "password",
        "value",
        "clientSecret",
        "accessKey",
        "secretKey",
        "sessionToken",
    ] {
        found.push(text(auth, key).to_string());
    }
    if text(auth, "type") == "basic" {
        let pair = format!("{}:{}", text(auth, "username"), text(auth, "password"));
        found.push(base64(pair.as_bytes()));
    }
    let url = text(request, "url");
    if let Ok(parsed) = url::Url::parse(url) {
        if let Some(password) = parsed.password() {
            let password = decoded(password);
            let pair = format!("{}:{password}", decoded(parsed.username()));
            found.push(base64(pair.as_bytes()));
            found.push(password);
        }
    }
    if let Some((_, query)) = url.split_once('?') {
        for (key, value) in query
            .split('#')
            .next()
            .unwrap_or("")
            .split('&')
            .filter_map(|p| p.split_once('='))
        {
            if secret_field_name(key) {
                found.push(value.to_string());
                found.push(decoded(value));
            }
        }
    }
    for list in ["headers", "params", "pathVariables"] {
        for row in rows(request, list).filter(|row| enabled(row)) {
            let (key, value) = (text(row, "key").to_ascii_lowercase(), text(row, "value"));
            if key == "authorization" || key == "proxy-authorization" {
                let rest = value
                    .split_once(char::is_whitespace)
                    .map_or(value, |(_, rest)| rest.trim());
                found.push(rest.to_string());
            } else if key == "cookie" {
                found.extend(
                    value
                        .split(';')
                        .filter_map(|p| p.split_once('='))
                        .map(|(_, v)| v.trim().to_string()),
                );
            } else if secret_field_name(&key) {
                found.push(value.to_string());
            }
        }
    }
    let body = &request["body"];
    match text(body, "type") {
        "form" | "urlencoded" => found.extend(
            rows(body, "fields")
                .filter(|row| secret_field_name(text(row, "key")))
                .map(|row| text(row, "value").to_string()),
        ),
        kind @ ("raw" | "graphql") => {
            let field = if kind == "raw" { "text" } else { "variables" };
            if let Ok(json) = serde_json::from_str::<Value>(text(body, field)) {
                json_secrets(&json, &mut found);
            }
        }
        _ => {}
    }
    found.retain(|value| !value.is_empty() && !(value.starts_with("{{") && value.ends_with("}}")));
    found
}
