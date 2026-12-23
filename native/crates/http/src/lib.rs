//! HTTP workspace storage, request preparation, and execution.

pub mod agent;
mod auth;
mod cookies;
mod deletion;
mod exchange;
mod export;
mod files;
mod import;
mod import_formats;
mod import_openapi;
mod machine;
mod mocks;
mod mutations;
mod oauth;
mod request_body;
mod resolve;
mod response_files;
mod risk;
mod run_data;
mod runner;
mod sanitize;
mod scope;
mod scripts;
mod secrets;
mod snippets;
mod tools;
mod transport;
mod trust;
mod validation;
mod variables;
mod websocket;
mod workspace;
mod workspace_private;

pub use auth::{apply_auth, apply_auth_for_request, digest_header};
pub use cookies::{cookie_domains, cookies_for, delete_cookie, merge_cookies, Cookie};
pub use deletion::{delete_folder_preview, delete_request_preview};
pub use exchange::{
    fetch_workspace_token, merge_script_scopes, prepare_socket, run_exchange, script_chain,
    send_secrets, Exchange, Exchanged, Socket,
};
pub use export::export_postman;
pub use files::{
    atomic_json, atomic_json_with_boundary, read_json, read_json_with_boundary, slug,
    validate_boundary, within,
};
pub use import::{fresh_import_id, import_file, import_postman, Imported};
pub use machine::{
    keep_run, load_machine_state, load_tabs, save_machine_state, save_tabs, MachineCipher,
    MACHINE_HISTORY_LIMIT, MACHINE_RUN_LIMIT,
};
pub use mocks::{MockHit, MockServer, MockServers};
pub use mutations::{
    add_environment, delete_collection, delete_environment, delete_folder, delete_request,
    duplicate_collection, move_item, rename_collection, rename_environment, save_collection,
    save_environment, save_folder, save_globals, save_request,
};
pub use oauth::{fetch_oauth_token, oauth_fields, OAuthTokenInfo};
pub use request_body::resolve_file;
pub use resolve::{
    mask_secrets, mask_text, request_secrets, resolve_request, secret_name, Resolved,
};
pub use response_files::{
    prune_responses, read_response, redact_response_file, save_response, INLINE_BODY_LIMIT,
    MAX_STORED_RESPONSE_BYTES,
};
pub use risk::{approval_risk, RequestRisk};
pub use runner::{
    ordered_requests, parse_data, run_collection, run_collection_controlled, run_collection_with,
    RunContext, RunProgress, RunStep, RunnerOptions,
};
pub use sanitize::{import_curl, sanitize_request, MovedSecrets};
pub use scope::{machine_file, workspace_key, WorkspaceSecrets};
pub use scripts::{run_script, script_request, ScriptInput, ScriptOutput};
pub use secrets::SecretProvider;
pub use snippets::generate_snippet;
pub use tools::{parse_curl, CurlImport};
pub use transport::{send_http, send_http_cancellable, send_with, SendOptions};
pub use trust::{add_trust, script_trust, ScriptTrust};
pub use validation::validate_http_request;
pub use variables::{describe_variables, replace_variables, resolve_variable};
pub use websocket::{
    ws_close, ws_connect, ws_connect_with_headers, ws_connect_with_options, ws_events,
    ws_next_event, ws_send, ws_url_with_params, SocketOptions, WebSocketSession, WS_MESSAGE_LIMIT,
};
pub use workspace::{load_workspace, save_workspace, transaction_workspace, workspace_root};
pub use workspace_private::{
    load_workspace_with_secrets, save_script_trust, save_workspace_with_secrets, sensitive,
};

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

/// Resolves request, folder, and collection authentication inheritance.
pub fn resolve_auth<'a>(
    request: &'a Value,
    folder: Option<&'a Value>,
    collection: Option<&'a Value>,
) -> &'a Value {
    let auth = |item: &'a Value| item.get("auth").unwrap_or(item);
    let request_auth = auth(request);
    if request_auth.get("type").and_then(Value::as_str) != Some("inherit") {
        return request_auth;
    }
    if let Some(folder) = folder {
        let folder_auth = auth(folder);
        if folder_auth.get("type").and_then(Value::as_str) != Some("inherit") {
            return folder_auth;
        }
    }
    collection.map(auth).unwrap_or(request_auth)
}

/// Redacts secret strings from JSON string fields while preserving its shape.
pub fn redact(value: &Value, secrets: &[String]) -> Value {
    match value {
        Value::String(text) => {
            let mut result = text.clone();
            for secret in secrets.iter().filter(|secret| secret.len() >= 6) {
                result = result.replace(secret, "\u{2022}\u{2022}\u{2022}\u{2022}");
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
