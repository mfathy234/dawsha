//! Validates minimum HTTP request shape and transport inputs.

use serde_json::Value;

/// Validates required request fields before storage or execution.
pub fn validate_http_request(request: &Value) -> Result<(), String> {
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .ok_or_else(|| "The request method is missing.".to_owned())?;
    let url = request
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "The request URL is missing.".to_owned())?;
    crate::validate_request(method, url)?;
    for field in ["id", "name"] {
        if request
            .get(field)
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            return Err(format!("The request {field} is missing."));
        }
    }
    Ok(())
}
