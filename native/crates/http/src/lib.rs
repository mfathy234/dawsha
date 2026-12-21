//! HTTP workspace storage, request preparation, and execution.

mod auth;
mod cookies;
mod files;
mod request_body;
mod response_files;
mod risk;
mod run_data;
mod runner;
mod secrets;
mod transport;
mod validation;
mod variables;
mod workspace;

pub use auth::apply_auth;
pub use cookies::{cookies_for, merge_cookies, Cookie};
pub use files::{atomic_json, read_json, slug, within};
pub use response_files::redact_response_file;
pub use risk::{approval_risk, RequestRisk};
pub use runner::{
    ordered_requests, parse_data, run_collection, run_collection_controlled, RunContext,
    RunProgress, RunStep, RunnerOptions,
};
pub use secrets::SecretProvider;
pub use transport::{send_http, send_http_cancellable};
pub use validation::validate_http_request;
pub use variables::{describe_variables, replace_variables};
pub use workspace::{load_workspace, save_workspace, workspace_root};

use serde_json::Value;

/// Validates an HTTP method and a nonempty absolute HTTP URL.
pub fn validate_request(method: &str, url: &str) -> Result<(), String> {
    if !["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"].contains(&method) {
        return Err("The HTTP method is not supported.".into());
    }
    let parsed = url::Url::parse(url).map_err(|_| "The request URL is invalid.".to_owned())?;
    if !["http", "https"].contains(&parsed.scheme()) || parsed.host_str().is_none() {
        return Err("Only absolute HTTP and HTTPS URLs are supported.".into());
    }
    Ok(())
}

/// Redacts secret strings from JSON string fields while preserving its shape.
pub fn redact(value: &Value, secrets: &[String]) -> Value {
    match value {
        Value::String(text) => {
            let mut result = text.clone();
            for secret in secrets.iter().filter(|secret| secret.len() >= 6) {
                result = result.replace(secret, "••••");
            }
            Value::String(result)
        }
        Value::Array(values) => {
            Value::Array(values.iter().map(|item| redact(item, secrets)).collect())
        }
        Value::Object(values) => Value::Object(
            values
                .iter()
                .map(|(key, item)| (key.clone(), redact(item, secrets)))
                .collect(),
        ),
        other => other.clone(),
    }
}
