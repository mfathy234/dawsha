//! The checks and texts around one tool request: the approval rule, what is shown, and what must not change.

use super::resolve::{by_id, enabled, resolve, rows, text, workspace_secrets, Resolved};
use super::send::Exchange;
use super::{confine, AgentAccess, AgentSettings};
use crate::RequestRisk;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const METHOD_SAFE: [&str; 3] = ["GET", "HEAD", "OPTIONS"];

/// Electron's `approvalPolicy`.
pub(super) fn policy(
    settings: &AgentSettings,
    method: &str,
    environment_id: Option<&str>,
    risk: Option<&RequestRisk>,
) -> Option<bool> {
    match settings.access {
        AgentAccess::Off => return Some(false),
        AgentAccess::NeverAsk => return Some(true),
        AgentAccess::AskAll => return None,
        AgentAccess::AskWrites => {}
    }
    if risk.is_some_and(|r| r.secret || r.file || r.new_host) {
        return None;
    }
    if METHOD_SAFE.contains(&method) {
        return Some(true);
    }
    let trusted = environment_id.is_some_and(|id| settings.trusted.iter().any(|t| t == id));
    (trusted && risk.is_none_or(|r| r.saved)).then_some(true)
}

/// The URL with the query rows and a query API key, as the transport will build it.
pub(super) fn full_url(request: &Value) -> Result<String, String> {
    let mut url =
        url::Url::parse(text(request, "url")).map_err(|_| "The request URL is invalid.")?;
    for row in rows(request, "params").filter(|row| enabled(row)) {
        if let (Some(key), Some(value)) = (row["key"].as_str(), row["value"].as_str()) {
            url.query_pairs_mut().append_pair(key, value);
        }
    }
    let mut url = url.to_string();
    if text(&request["auth"], "type") == "apikey" {
        crate::apply_auth_for_request(
            &request["auth"],
            &mut url,
            &mut BTreeMap::new(),
            text(request, "method"),
            &[],
        )?;
    }
    Ok(url)
}

/// Text from a file or an agent without the characters that could disguise what is shown.
pub(super) fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| {
            (!c.is_control() || matches!(c, '\n' | '\t'))
                && !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect()
}

pub(super) fn cut(text: &str, bytes: usize) -> &str {
    let mut end = bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// What a waiting approval was built from. It must be the same when the answer comes.
pub(super) fn fingerprint(x: &Exchange<'_>, workspace: &Value) -> String {
    json!([
        by_id(workspace, "collections", x.collection_id.as_deref()),
        by_id(workspace, "environments", x.environment_id.as_deref()),
        workspace["globals"],
        workspace["storedSecrets"],
    ])
    .to_string()
}

/// Whether the request goes to a host no saved request of the workspace uses, and what else it could leak.
pub(super) fn risk(x: &Exchange<'_>, resolved: &Resolved) -> RequestRisk {
    let id = text(&resolved.request, "id");
    let saved = by_id(x.workspace, "collections", x.collection_id.as_deref())
        .is_some_and(|collection| collection["requests"].get(id).is_some());
    let host = |url: &str| url::Url::parse(url).ok()?.host_str().map(str::to_owned);
    let mut known = Vec::new();
    for collection in rows(x.workspace, "collections") {
        for request in collection["requests"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
        {
            let filled = resolve(
                request,
                x.workspace,
                collection["id"].as_str(),
                x.environment_id.as_deref(),
                &BTreeMap::new(),
            );
            known.extend(host(text(&filled.request, "url")));
        }
    }
    let secrets = workspace_secrets(x.workspace);
    crate::approval_risk(
        &resolved.request,
        saved,
        &known,
        &secrets,
        resolved.uses_secret || x.curl_secret,
    )
}

/// Makes every file of the body a resolved path inside the project.
pub(super) fn confine_files(request: &mut Value, root: &std::path::Path) -> Result<(), String> {
    let kind = text(&request["body"], "type").to_string();
    let inside = |path: &str| confine(root, path).map(|p| p.to_string_lossy().into_owned());
    if kind == "binary" {
        let path = inside(text(&request["body"], "file"))?;
        request["body"]["file"] = Value::String(path);
    } else if kind == "form" {
        for field in request["body"]["fields"]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            if enabled(field) && text(field, "type") == "file" {
                let path = inside(text(field, "value"))?;
                field["value"] = Value::String(path);
            }
        }
    }
    Ok(())
}

pub(super) fn body_preview(body: &Value) -> String {
    match text(body, "type") {
        "raw" => text(body, "text").to_string(),
        "" | "none" => String::new(),
        "binary" => format!("File: {}", text(body, "file").trim_start_matches(r"\\?\")),
        _ => body.to_string().replace(r"\\\\?\\", ""),
    }
}

pub(super) fn failure_code(message: &str) -> &'static str {
    let lower = message.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    if has(&["cancelled"]) {
        "cancelled"
    } else if has(&["timed out", "timeout"]) {
        "timeout"
    } else if has(&["dns", "resolve", "no such host"]) {
        "dns"
    } else if has(&["refused"]) {
        "connection_refused"
    } else if has(&["tls", "certificate"]) {
        "tls"
    } else if has(&["size limit", "too large"]) {
        "too_large"
    } else if has(&["url is invalid", "not supported", "only absolute"]) {
        "bad_request"
    } else {
        "other"
    }
}

/// An OAuth request is sent with the token already stored; agents do not fetch one.
pub(super) fn stored_token(
    request: &mut Value,
    workspace: &Value,
    environment_id: Option<&str>,
) -> Result<Option<String>, String> {
    if text(&request["auth"], "type") != "oauth2" {
        return Ok(None);
    }
    let name = text(&request["auth"], "tokenVariable").to_string();
    let environment = by_id(workspace, "environments", environment_id);
    let token = environment
        .into_iter()
        .flat_map(|env| rows(env, "variables"))
        .chain(rows(workspace, "globals"))
        .find(|row| text(row, "key") == name && !text(row, "currentValue").is_empty())
        .map(|row| text(row, "currentValue").to_string())
        .ok_or_else(|| {
            "Fetch an OAuth access token in Dawsha before an agent sends this request.".to_string()
        })?;
    request["auth"] = json!({"type": "bearer", "token": token});
    Ok(Some(token))
}
