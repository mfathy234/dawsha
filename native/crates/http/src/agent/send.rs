//! One request from a tool: resolved, checked, shown to the person when the rules ask, sent, masked and capped.

use super::args::{request_paths, short, Action, Kind};
use super::checks::{
    body_preview, confine_files, cut, failure_code, fingerprint, full_url, plain, policy, risk,
    stored_token,
};
use super::resolve::{by_id, resolve, rows, text, workspace_secrets, Resolved};
use super::secrets::literal_secrets;
use super::{fail, AgentHost, Approval, Caller, Fail, HttpAgentBridge, Mask, Secret};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// How much of a response body an agent is given.
const BODY_LIMIT: usize = 20 * 1024;
const SENT_PREVIEW_CAP: usize = 20_000;
const CURL_TOKEN: &str = "__dawsha_curl_token";
const METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

/// The most of a kept body, in characters, as the window keeps its own.
const KEPT_BODY_CHARS: usize = 200_000;

/// One request and what it is resolved against.
pub(super) struct Exchange<'a> {
    pub workspace: &'a Value,
    pub collection_id: Option<String>,
    pub environment_id: Option<String>,
    pub request: Value,
    pub variables: BTreeMap<String, String>,
    /// A token written into a curl command counts as a secret.
    pub curl_secret: bool,
    pub run_id: Option<&'a str>,
}

pub(super) fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

pub(super) fn fresh_id(prefix: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!(
        "{prefix}-{}-{}",
        now_millis(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

struct Ready {
    request: Value,
    mask: Mask,
    warning: Option<&'static str>,
}

impl<H: AgentHost> HttpAgentBridge<H> {
    /// `http run` and `http send`.
    pub(super) fn one(
        &self,
        action: &Action,
        caller: &Caller,
        secret: &Secret<'_>,
        workspace: Value,
    ) -> Result<Value, Fail> {
        let environment_id = self.environment(caller, &workspace, action.environment.as_deref())?;
        let mut variables = action.variables.clone();
        let mut curl_secret = false;
        let (request, collection_id) = if action.kind == Kind::Run {
            rows(&workspace, "collections")
                .flat_map(|c| {
                    request_paths(c, None)
                        .into_iter()
                        .map(move |saved| (c, saved))
                })
                .find(|(_, s)| s.path == action.target || text(s.request, "id") == action.target)
                .map(|(c, s)| (s.request.clone(), Some(text(c, "id").to_string())))
                .ok_or_else(|| {
                    fail(
                        "bad_request",
                        format!(
                            "No saved HTTP request '{}'. Run dawsha http list.",
                            short(&action.target)
                        ),
                    )
                })?
        } else {
            (raw_request(action, &mut variables, &mut curl_secret)?, None)
        };
        let exchange = Exchange {
            workspace: &workspace,
            collection_id,
            environment_id,
            request,
            variables,
            curl_secret,
            run_id: None,
        };
        let result = self.exchange(caller, secret, &exchange);
        let kept = match &result {
            Ok(response) => json!({"ok": true, "response": response}),
            Err(error) => {
                json!({"ok": false, "code": error.code, "message": error.message, "logs": []})
            }
        };
        self.remember(&caller.pane_id, kept);
        result
    }

    /// Sends one request and records it in history, masked.
    pub(super) fn exchange(
        &self,
        caller: &Caller,
        secret: &Secret<'_>,
        x: &Exchange<'_>,
    ) -> Result<Value, Fail> {
        let resolved = resolve(
            &x.request,
            x.workspace,
            x.collection_id.as_deref(),
            x.environment_id.as_deref(),
            &x.variables,
        );
        let mut secrets = resolved.secrets.clone();
        secrets.extend(workspace_secrets(x.workspace));
        secrets.extend(literal_secrets(&x.request));
        if let Some(token) = x.variables.get(CURL_TOKEN) {
            secrets.push(token.clone());
        }
        let mut url = text(&resolved.request, "url").to_string();
        // The project's own jar, as for the person's sends; its values are secrets to the agent.
        let before = self.host.cookies(&caller.project);
        secrets.extend(before.iter().map(|cookie| cookie.value.clone()));
        let mut kept = None;
        let result = self
            .prepare(caller, secret, x, resolved, &mut secrets)
            .and_then(|ready| {
                let cap = self.host.settings().body_cap;
                let cancelled = self.host.cancel_flag(&caller.pane_id);
                // Access may have been turned off, or the pane closed, while the person was deciding.
                self.authorize(secret)?;
                url = text(&ready.request, "url").to_string();
                // The window's own transport, held to the project's files.
                let options = crate::SendOptions {
                    body_cap_bytes: cap,
                    project_dir: Some(&caller.project),
                    cancelled: Some(&cancelled),
                    user_files: false,
                };
                let mut jar = before.clone();
                let sent = crate::send_with(&ready.request, &options, &mut jar);
                secrets.extend(jar.iter().map(|cookie| cookie.value.clone()));
                if jar != before {
                    self.host.keep_cookies(&caller.project, &before, &jar);
                }
                let response = sent.map_err(|message| {
                    fail(failure_code(&message), Mask::new(&secrets).text(&message))
                })?;
                let (given, whole) = finish(response, ready, &secrets);
                kept = Some(whole);
                Ok(given)
            });
        let response = result.as_ref().ok();
        let mask = Mask::new(&secrets);
        let mut entry = json!({
            "id": fresh_id("history"),
            "at": now_millis(),
            "method": x.request["method"],
            "url": mask.text(response.and_then(|r| r["sent"]["url"].as_str()).unwrap_or(&url)),
            "status": response.map(|r| r["status"].clone()),
            "totalMs": response.map(|r| r["timing"]["totalMs"].clone()),
            "bodyBytes": response.map(|r| r["bodyBytes"].clone()),
            "caller": {"kind": "agent", "paneId": caller.pane_id, "agent": caller.agent, "title": caller.agent},
            "paneId": caller.pane_id,
            "requestId": x.request["id"],
            "collectionId": x.collection_id,
            "runId": x.run_id,
        });
        entry["response"] = match (kept, &result) {
            (Some(response), _) => response,
            (None, Err(error)) => json!({"error": mask.text(&error.message)}),
            (None, Ok(_)) => Value::Null,
        };
        self.host.record(&caller.project, entry);
        result.map_err(|error| fail(&error.code, mask.text(&error.message)))
    }

    fn prepare(
        &self,
        caller: &Caller,
        secret: &Secret<'_>,
        x: &Exchange<'_>,
        resolved: Resolved,
        secrets: &mut Vec<String>,
    ) -> Result<Ready, Fail> {
        let bad = |message: String| fail("bad_request", message);
        let collection = by_id(x.workspace, "collections", x.collection_id.as_deref());
        let has_scripts = crate::script_chain(collection, &x.request)
            .iter()
            .any(|item| {
                !text(item, "preRequest").is_empty() || !text(item, "postResponse").is_empty()
            });
        let risk = risk(x, &resolved);
        let mut request = resolved.request;
        if text(&request, "kind") == "graphql" || text(&request["body"], "type") == "graphql" {
            request["method"] = json!("POST");
        }
        confine_files(&mut request, &caller.root).map_err(bad)?;
        let shown = request.clone();
        let token =
            stored_token(&mut request, x.workspace, x.environment_id.as_deref()).map_err(bad)?;
        secrets.extend(token);
        crate::validate_request(text(&request, "method"), text(&request, "url")).map_err(bad)?;
        let mask = Mask::new(secrets);
        let settings = self.host.settings();
        let method = text(&request, "method").to_string();
        match policy(&settings, &method, x.environment_id.as_deref(), Some(&risk)) {
            Some(true) => {}
            Some(false) => return Err(fail("denied", "HTTP request denied or cancelled")),
            None => {
                let environment = by_id(x.workspace, "environments", x.environment_id.as_deref());
                let approval = Approval {
                    pane_id: caller.pane_id.clone(),
                    agent: caller.agent.clone(),
                    project: caller.project.clone(),
                    environment_id: environment.and(x.environment_id.clone()),
                    environment_name: plain(
                        environment.map_or("No environment", |env| text(env, "name")),
                    ),
                    method,
                    url: mask.text(&full_url(&shown).map_err(bad)?),
                    body_preview: cut(
                        &plain(&mask.text(&body_preview(&shown["body"]))),
                        SENT_PREVIEW_CAP,
                    )
                    .to_string(),
                    request_name: x
                        .collection_id
                        .as_ref()
                        .map(|_| plain(&mask.text(text(&shown, "name")))),
                };
                let before = fingerprint(x, x.workspace);
                if !self.host.approve(approval) {
                    self.authorize(secret)?;
                    return Err(fail("denied", "HTTP request denied or cancelled"));
                }
                self.authorize(secret)?;
                let now = self
                    .host
                    .load_workspace(&caller.project)
                    .map_err(|message| fail("other", message))?;
                if fingerprint(x, &now) != before {
                    return Err(fail(
                        "denied",
                        "HTTP request denied: it changed while waiting for approval.",
                    ));
                }
            }
        }
        Ok(Ready {
            request,
            mask,
            warning: has_scripts
                .then_some("Collection scripts are not trusted on this machine; scripts skipped."),
        })
    }
}

/// The response as the agent gets it (the body file removed, everything masked, then cut to size) and the same
/// masked one as History keeps it.
fn finish(mut response: Value, ready: Ready, secrets: &[String]) -> (Value, Value) {
    if let Some(file) = response["bodyFile"].as_str() {
        // The unmasked bytes are not left behind, and the agent is never given the path.
        let _ = std::fs::remove_file(file);
    }
    response["bodyFile"] = Value::Null;
    let mut all = secrets.to_vec();
    for header in rows(&response, "headers") {
        if text(header, "key").eq_ignore_ascii_case("set-cookie") {
            let pair = text(header, "value").split(';').next().unwrap_or("");
            all.extend(pair.split_once('=').map(|(_, value)| value.to_string()));
        }
    }
    for header in rows(&response["sent"], "headers") {
        // A Digest or AWS signature made while sending.
        if text(header, "key").eq_ignore_ascii_case("authorization") {
            let value = text(header, "value");
            all.push(
                value
                    .split_once(' ')
                    .map_or(value, |(_, rest)| rest)
                    .to_string(),
            );
        }
    }
    let mask = if all.len() == secrets.len() {
        ready.mask
    } else {
        Mask::new(&all)
    };
    // The transport cut this preview before masking: drop the tail where half a secret could sit.
    let preview = response["sent"]["bodyPreview"]
        .as_str()
        .unwrap_or("")
        .to_string();
    if preview.len() >= SENT_PREVIEW_CAP {
        let keep = preview.len().saturating_sub(mask.longest());
        response["sent"]["bodyPreview"] = Value::String(cut(&preview, keep).to_string());
    }
    let mut masked = mask.value(&response);
    let mut whole = masked.clone();
    let long = whole["bodyText"].as_str().and_then(|body| {
        body.char_indices()
            .nth(KEPT_BODY_CHARS)
            .map(|(end, _)| body[..end].to_owned())
    });
    if let Some(body) = long {
        whole["bodyText"] = Value::String(body);
        whole["truncated"] = Value::Bool(true);
    }
    for pointer in ["/bodyText", "/sent/bodyPreview"] {
        if let Some(value) = masked.pointer_mut(pointer) {
            if let Some(body) = value.as_str() {
                *value = Value::String(cut(body, BODY_LIMIT).to_string());
            }
        }
    }
    if let Some(warning) = ready.warning {
        masked["logs"] = json!([{"level": "warn", "text": warning, "phase": "pre"}]);
        whole["logs"] = masked["logs"].clone();
    }
    (masked, whole)
}

fn raw_request(
    action: &Action,
    variables: &mut BTreeMap<String, String>,
    curl_secret: &mut bool,
) -> Result<Value, Fail> {
    let bad = |message: &str| fail("bad_request", message);
    let target = action.target.as_str();
    let mut words = target.split_whitespace();
    let first = words.next().unwrap_or("");
    if first.eq_ignore_ascii_case("curl") {
        let parsed = crate::parse_curl(target, false).map_err(|message| {
            // The parser quotes a malformed header, which may hold a credential.
            let quoted = message.starts_with("Invalid curl header");
            bad(&short(if quoted {
                "Invalid curl header."
            } else {
                &message
            }))
        })?;
        let mut request = parsed.request;
        request["id"] = json!(fresh_id("request"));
        if let Some(token) = parsed.secrets.get("token") {
            request["auth"]["token"] = json!(format!("{{{{{CURL_TOKEN}}}}}"));
            variables.insert(CURL_TOKEN.to_string(), token.clone());
        }
        *curl_secret = !parsed.secrets.is_empty() || !literal_secrets(&request).is_empty();
        return Ok(request);
    }
    let method = first.to_ascii_uppercase();
    let (Some(url), None) = (words.next(), words.next()) else {
        return Err(bad("Send needs a curl command, or METHOD URL."));
    };
    if !METHODS.contains(&method.as_str()) {
        return Err(bad("Send needs a curl command, or METHOD URL."));
    }
    let mut headers = Vec::new();
    for header in &action.headers {
        let (key, value) = header
            .split_once(':')
            .filter(|(key, _)| !key.is_empty())
            .ok_or_else(|| bad("Headers must use Name: value."))?;
        headers.push(json!({"key": key.trim(), "value": value.trim(), "enabled": true}));
    }
    let body = action.data.as_ref().map_or_else(
        || json!({"type": "none"}),
        |text| json!({"type": "raw", "language": "text", "text": text}),
    );
    Ok(
        json!({"id": fresh_id("request"), "name": "Agent request", "kind": "http", "method": method,
        "url": url, "params": [], "pathVariables": [], "headers": headers, "body": body,
        "auth": {"type": "none"}, "scripts": {"preRequest": "", "postResponse": ""}, "settings": {}, "examples": []}),
    )
}
