//! Validates the saved HTTP request shape before building or sending it.

use serde_json::Value;

/// Validates required request fields and the Dawsha 1 request model's bounds.
pub fn validate_http_request(request: &Value) -> Result<(), String> {
    for (field, max) in [
        ("id", 599usize),
        ("name", 32 * 1024 * 1024),
        ("url", 32 * 1024 * 1024),
    ] {
        let value = request
            .get(field)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("The request {field} is missing."))?;
        validate_text(value, max).map_err(|_| format!("The request {field} is invalid."))?;
        if field == "id"
            && (value.is_empty() || ["__proto__", "prototype", "constructor"].contains(&value))
        {
            return Err("The request id is invalid.".into());
        }
    }
    let kind = text_field(request, "kind")?;
    if !["http", "graphql", "websocket"].contains(&kind) {
        return Err("The request kind is not supported.".into());
    }
    let method = text_field(request, "method")?;
    crate::validate_request(method, text_field(request, "url")?)?;
    for field in ["params", "pathVariables", "headers"] {
        validate_rows(request.get(field), field)?;
    }
    validate_body(request.get("body").ok_or("The request body is missing.")?)?;
    validate_auth(
        request
            .get("auth")
            .ok_or("The request authentication is missing.")?,
    )?;
    let scripts = request
        .get("scripts")
        .filter(|value| value.is_object())
        .ok_or("The request scripts are invalid.")?;
    for field in ["preRequest", "postResponse"] {
        validate_text(text_field(scripts, field)?, 32 * 1024 * 1024)?;
    }
    if !request.get("settings").is_some_and(Value::is_object)
        || !request.get("examples").is_some_and(Value::is_array)
    {
        return Err("The request settings or examples are invalid.".into());
    }
    Ok(())
}

fn text_field<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("The request {key} is invalid."))
}
fn validate_text(text: &str, max: usize) -> Result<(), String> {
    if text.len() <= max && !text.contains('\0') {
        Ok(())
    } else {
        Err("The text is too long or contains a null character.".into())
    }
}
fn validate_rows(value: Option<&Value>, label: &str) -> Result<(), String> {
    let rows = value
        .and_then(Value::as_array)
        .ok_or_else(|| format!("The request {label} are invalid."))?;
    if rows.len() >= 100_000 {
        return Err(format!("The request {label} are invalid."));
    }
    for row in rows {
        if !row.is_object()
            || text_field(row, "key").is_err()
            || text_field(row, "value").is_err()
            || !row.get("enabled").is_some_and(Value::is_boolean)
        {
            return Err(format!("The request {label} are invalid."));
        }
        validate_text(text_field(row, "key")?, 32 * 1024 * 1024)?;
        validate_text(text_field(row, "value")?, 32 * 1024 * 1024)?;
    }
    Ok(())
}
fn validate_body(body: &Value) -> Result<(), String> {
    if !body.is_object() {
        return Err("The request body is invalid.".into());
    }
    match text_field(body, "type")? {
        "none" => Ok(()),
        "raw" => {
            validate_text(text_field(body, "text")?, 32 * 1024 * 1024)?;
            if ["json", "text", "xml", "html", "javascript"]
                .contains(&text_field(body, "language")?)
            {
                Ok(())
            } else {
                Err("The raw body language is not supported.".into())
            }
        }
        "binary" => validate_text(text_field(body, "file")?, 32 * 1024 * 1024),
        "graphql" => {
            validate_text(text_field(body, "query")?, 32 * 1024 * 1024)?;
            validate_text(text_field(body, "variables")?, 32 * 1024 * 1024)
        }
        "form" | "urlencoded" => validate_rows(body.get("fields"), "body fields"),
        _ => Err("The request body type is not supported.".into()),
    }
}
fn validate_auth(auth: &Value) -> Result<(), String> {
    let kind = text_field(auth, "type")?;
    if ![
        "inherit", "none", "bearer", "basic", "apikey", "oauth2", "digest", "aws", "ntlm",
    ]
    .contains(&kind)
    {
        return Err("The authentication type is not supported.".into());
    }
    let fields: &[&str] = match kind {
        "bearer" => &["token"],
        "basic" | "digest" | "ntlm" => &["username", "password"],
        "apikey" => &["key", "value", "addTo"],
        "aws" => &["accessKey", "secretKey", "region", "service"],
        _ => &[],
    };
    for field in fields {
        validate_text(text_field(auth, field)?, 32 * 1024 * 1024)?;
    }
    if kind == "apikey" && !["header", "query"].contains(&text_field(auth, "addTo")?) {
        return Err("The API key destination is invalid.".into());
    }
    Ok(())
}
