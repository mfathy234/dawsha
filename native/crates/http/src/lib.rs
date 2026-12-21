//! HTTP workspace storage, request preparation, and execution.

mod auth;
mod cookies;
mod deletion;
mod files;
mod machine;
mod mutations;
mod response_files;
mod risk;
mod runner;
mod secrets;
mod transport;
mod validation;
mod variables;
mod workspace;
mod workspace_private;

pub use auth::apply_auth;
pub use cookies::{cookies_for, merge_cookies, Cookie};
pub use deletion::{delete_folder_preview, delete_request_preview};
pub use files::{atomic_json, read_json, slug, within};
pub use machine::{load_machine_state, save_machine_state, MachineCipher};
pub use mutations::{
    add_environment, delete_environment, delete_folder, delete_request, duplicate_collection,
    move_item, rename_collection, rename_environment, save_folder, save_request,
};
pub use response_files::{
    prune_responses, read_response, redact_response_file, save_response, INLINE_BODY_LIMIT,
    MAX_STORED_RESPONSE_BYTES,
};
pub use risk::{approval_risk, RequestRisk};
pub use runner::{ordered_requests, run_collection, RunStep};
pub use secrets::SecretProvider;
pub use transport::send_http;
pub use validation::validate_http_request;
pub use variables::{describe_variables, replace_variables};
pub use workspace::{load_workspace, save_workspace, workspace_root};
pub use workspace_private::{load_workspace_with_secrets, save_workspace_with_secrets};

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
