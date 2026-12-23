//! The one way a request leaves the window: variables, scripts, OAuth, cookies, then masking.

use crate::resolve::{
    by_id, collection_values, current_values, env_value, mask_secrets, mask_text, request_secrets,
    resolve_request, secret_name,
};
use crate::SocketOptions;
use crate::{
    apply_auth, cookies_for, oauth_fields, redact_response_file, run_script, send_with,
    ws_url_with_params, Cookie, ScriptInput, ScriptOutput, SendOptions,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

/// One request with everything it is sent from.
pub struct Exchange<'a> {
    /// The request as saved or edited.
    pub request: &'a Value,
    /// Collection that owns it.
    pub collection_id: Option<&'a str>,
    /// Active environment.
    pub environment_id: Option<&'a str>,
    /// Runner data of this iteration.
    pub variables: &'a BTreeMap<String, String>,
    /// Whether the collection's scripts are trusted to run.
    pub scripts: bool,
    /// Longest response body kept as text.
    pub body_cap_bytes: usize,
    /// Folder that relative body files start from.
    pub project_dir: Option<&'a str>,
    /// Set to stop the send.
    pub cancelled: Option<&'a AtomicBool>,
}

/// What a send leaves behind. Everything meant to be shown is already masked.
pub struct Exchanged {
    /// The masked response, or the masked reason there is none.
    pub response: Result<Value, String>,
    /// The request that went out, masked.
    pub request: Value,
    /// Values that must stay hidden.
    pub secrets: Vec<String>,
}

/// Runs the pre-request scripts, fills the request, sends it and runs the response scripts.
/// Scripts and OAuth change `workspace`; `cookies` takes what the servers set.
pub fn run_exchange(
    input: &Exchange<'_>,
    workspace: &mut Value,
    cookies: &mut Vec<Cookie>,
) -> Exchanged {
    let mut secrets = request_secrets(input.request);
    let mut shown = input.request.clone();
    let response = exchange(input, workspace, cookies, &mut secrets, &mut shown);
    secrets.extend(cookies.iter().map(|cookie| cookie.value.clone()));
    secrets.sort();
    secrets.dedup();
    let response = match response {
        Ok(response) => Ok(mask_secrets(&response, &secrets)),
        Err(error) => Err(mask_text(&error, &secrets)),
    };
    Exchanged {
        response,
        request: mask_secrets(&shown, &secrets),
        secrets,
    }
}

fn exchange(
    input: &Exchange<'_>,
    workspace: &mut Value,
    cookies: &mut Vec<Cookie>,
    secrets: &mut Vec<String>,
    shown: &mut Value,
) -> Result<Value, String> {
    let resolve = |request: &Value, workspace: &Value, variables: &BTreeMap<String, String>| {
        resolve_request(
            request,
            workspace,
            input.collection_id,
            input.environment_id,
            variables,
        )
    };
    let chain = script_chain(
        by_id(workspace, "collections", input.collection_id),
        input.request,
    );
    let mut logs = Vec::new();
    if !input.scripts && chain.iter().any(has_script) {
        logs.push(json!({"level":"warn","phase":"pre","text":"Collection scripts are not trusted on this machine; scripts skipped."}));
    }
    let initial = resolve(input.request, workspace, input.variables);
    secrets.extend(initial.secrets.clone());
    *shown = initial.request.clone();
    let approved = request_files(&initial.request);
    let mut request = input.request.clone();
    freeze_files(&mut request, &initial.request);
    let mut variables = input.variables.clone();
    let mut tests = Vec::new();
    if input.scripts {
        for scripts in &chain {
            let source = scripts["preRequest"].as_str().unwrap_or("");
            if source.trim().is_empty() {
                continue;
            }
            let output = script(
                input, workspace, cookies, source, &request, None, &variables,
            )?;
            request = output.request.clone();
            variables = output.variables.clone();
            tests.extend(output.tests.clone());
            logs.extend(output.logs.clone());
            apply_script_output(
                workspace,
                &output,
                input.collection_id,
                input.environment_id,
            );
        }
    }
    let resolved = resolve(&request, workspace, &variables);
    if request_files(&resolved.request)
        .iter()
        .any(|path| !approved.contains(path))
    {
        return Err("Scripts cannot introduce filesystem file paths".into());
    }
    secrets.extend(resolved.secrets);
    let mut request = resolved.request;
    if request["body"]["type"] == "graphql" {
        request["method"] = json!("POST");
    }
    *shown = request.clone();
    if request["auth"]["type"] == "oauth2" {
        let name = request["auth"]["tokenVariable"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let expires = token_variable(
            workspace,
            input.environment_id,
            &format!("{name}_expires_at"),
        )
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
        if token_variable(workspace, input.environment_id, &name).is_none()
            || expires != 0 && expires < now_ms()
        {
            fetch_workspace_token(
                input.request,
                workspace,
                input.collection_id,
                input.environment_id,
            )?;
        }
        let token = token_variable(workspace, input.environment_id, &name).unwrap_or_default();
        secrets.push(token.clone());
        request["auth"] = json!({"type":"bearer","token":token});
    }
    let options = SendOptions {
        body_cap_bytes: input.body_cap_bytes,
        project_dir: input.project_dir,
        cancelled: input.cancelled,
        user_files: true,
    };
    let mut response = send_with(&request, &options, cookies)?;
    for header in response["headers"].as_array().into_iter().flatten() {
        if header["key"]
            .as_str()
            .is_some_and(|key| key.eq_ignore_ascii_case("set-cookie"))
        {
            let value = header["value"].as_str().unwrap_or("");
            let value = value.split(';').next().unwrap_or("");
            if let Some((_, value)) = value.split_once('=') {
                secrets.push(value.to_owned());
            }
        }
    }
    if input.scripts {
        for scripts in chain.iter().rev() {
            let source = scripts["postResponse"].as_str().unwrap_or("");
            if source.trim().is_empty() {
                continue;
            }
            match script(
                input,
                workspace,
                cookies,
                source,
                &request,
                Some(response.clone()),
                &variables,
            ) {
                Ok(output) => {
                    variables = output.variables.clone();
                    tests.extend(output.tests.clone());
                    logs.extend(output.logs.clone());
                    apply_script_output(
                        workspace,
                        &output,
                        input.collection_id,
                        input.environment_id,
                    );
                }
                // The answer arrived; a broken script is reported beside it.
                Err(error) => logs.push(json!({"level":"error","phase":"post","text":error})),
            }
        }
    }
    secrets.extend(scope_secrets(workspace, input.environment_id));
    if let Some(path) = response["bodyFile"].as_str() {
        redact_response_file(std::path::Path::new(path), secrets)?;
    }
    response["tests"] = Value::Array(tests);
    response["logs"] = Value::Array(logs);
    Ok(response)
}

fn script(
    input: &Exchange<'_>,
    workspace: &Value,
    cookies: &mut Vec<Cookie>,
    source: &str,
    request: &Value,
    response: Option<Value>,
    variables: &BTreeMap<String, String>,
) -> Result<ScriptOutput, String> {
    let phase = if response.is_some() { "post" } else { "pre" };
    let environment = by_id(workspace, "environments", input.environment_id);
    let collection = by_id(workspace, "collections", input.collection_id);
    run_script(
        source,
        ScriptInput {
            request: request.clone(),
            response,
            phase: phase.to_owned(),
            variables: variables.clone(),
            iteration_data: input.variables.clone(),
            environment: current_values(environment.and_then(|item| item.get("variables"))),
            collection: collection_values(collection.and_then(|item| item.get("variables"))),
            globals: current_values(workspace.get("globals")),
        },
        &mut |nested: Value| {
            let resolved =
                resolve_request(&nested, workspace, None, input.environment_id, variables);
            if !request_files(&resolved.request).is_empty() {
                return Err("Scripts cannot introduce filesystem file paths".into());
            }
            let options = SendOptions {
                body_cap_bytes: input.body_cap_bytes,
                project_dir: input.project_dir,
                cancelled: input.cancelled,
                user_files: false,
            };
            send_with(&resolved.request, &options, cookies)
                .map_err(|error| mask_text(&error, &resolved.secrets))
        },
    )
}

/// The scripts that run around a request: its collection's, its folders' and its own.
pub fn script_chain(collection: Option<&Value>, request: &Value) -> Vec<Value> {
    let own = request["scripts"].clone();
    let Some(collection) = collection else {
        return vec![own];
    };
    fn visit(
        collection: &Value,
        order: &Value,
        id: &str,
        chain: &mut Vec<Value>,
        depth: usize,
    ) -> bool {
        for child in order
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if child == id {
                return true;
            }
            let Some(folder) = collection["folders"].get(child) else {
                continue;
            };
            if depth > 32 {
                continue;
            }
            chain.push(folder["scripts"].clone());
            if visit(collection, &folder["order"], id, chain, depth + 1) {
                return true;
            }
            chain.pop();
        }
        false
    }
    let mut chain = vec![collection["scripts"].clone()];
    let id = request["id"].as_str().unwrap_or("");
    if !visit(collection, &collection["order"], id, &mut chain, 0) {
        chain.truncate(1);
    }
    chain.push(own);
    chain
}

fn has_script(scripts: &Value) -> bool {
    ["preRequest", "postResponse"].iter().any(|phase| {
        scripts[*phase]
            .as_str()
            .is_some_and(|text| !text.is_empty())
    })
}

fn request_files(request: &Value) -> Vec<String> {
    let body = &request["body"];
    match body["type"].as_str() {
        Some("binary") => vec![body["file"].as_str().unwrap_or("").to_owned()],
        Some("form") => body["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|field| field["type"] == "file" && field["enabled"] != false)
            .map(|field| field["value"].as_str().unwrap_or("").to_owned())
            .collect(),
        _ => Vec::new(),
    }
}

/// Keeps the file paths as first resolved, so a script cannot point them elsewhere.
fn freeze_files(request: &mut Value, resolved: &Value) {
    match resolved["body"]["type"].as_str() {
        Some("binary") => request["body"]["file"] = resolved["body"]["file"].clone(),
        Some("form") => {
            let fields = resolved["body"]["fields"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if let Some(rows) = request["body"]["fields"].as_array_mut() {
                for (row, filled) in rows.iter_mut().zip(fields) {
                    if row["type"] == "file" {
                        row["value"] = filled["value"].clone();
                    }
                }
            }
        }
        _ => {}
    }
}

fn environment_mut<'a>(workspace: &'a mut Value, id: Option<&str>) -> Option<&'a mut Value> {
    let id = id?;
    workspace
        .get_mut("environments")?
        .as_array_mut()?
        .iter_mut()
        .find(|item| item["id"].as_str() == Some(id))
}

fn collection_mut<'a>(workspace: &'a mut Value, id: Option<&str>) -> Option<&'a mut Value> {
    let id = id?;
    workspace
        .get_mut("collections")?
        .as_array_mut()?
        .iter_mut()
        .find(|item| item["id"].as_str() == Some(id))
}

fn updated_rows(rows: &Value, values: &BTreeMap<String, String>) -> Value {
    let previous = |key: &str| {
        rows.as_array()
            .into_iter()
            .flatten()
            .find(|row| row["key"].as_str() == Some(key))
    };
    let mut output: Vec<Value> = rows
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["enabled"] == false)
        .cloned()
        .collect();
    for (key, value) in values {
        let old = previous(key);
        let kind = if secret_name(key) {
            json!("secret")
        } else {
            old.map_or_else(|| json!("default"), |row| row["type"].clone())
        };
        let shared = old.map_or_else(|| json!(""), |row| row["sharedValue"].clone());
        if old.is_some_and(|row| env_value(row) == value && row["enabled"] != false) {
            output.extend(old.cloned());
        } else {
            output.push(json!({"key":key,"type":kind,"sharedValue":shared,"currentValue":value,"enabled":true}));
        }
    }
    // Rows keep their places; new ones follow.
    let place = |row: &Value| {
        rows.as_array()
            .into_iter()
            .flatten()
            .position(|old| old["key"] == row["key"])
            .unwrap_or(usize::MAX)
    };
    output.sort_by_key(place);
    Value::Array(output)
}

fn apply_script_output(
    workspace: &mut Value,
    output: &ScriptOutput,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
) {
    if current_values(workspace.get("globals")) != output.globals {
        workspace["globals"] = updated_rows(&workspace["globals"], &output.globals);
    }
    if let Some(environment) = environment_mut(workspace, environment_id) {
        if current_values(environment.get("variables")) != output.environment {
            environment["variables"] = updated_rows(&environment["variables"], &output.environment);
        }
    }
    if let Some(collection) = collection_mut(workspace, collection_id) {
        if collection_values(collection.get("variables")) != output.collection {
            collection["variables"] = Value::Array(
                output
                    .collection
                    .iter()
                    .map(|(key, value)| json!({"key":key,"value":value,"enabled":true}))
                    .collect(),
            );
        }
    }
}

/// Carries what a send changed (`before` to `after`) into `current`, key by key, so an edit made
/// while the request was in flight wins. Returns whether anything changed.
pub fn merge_script_scopes(
    current: &mut Value,
    before: &Value,
    after: &Value,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
) -> bool {
    let mut changed = merge_rows(
        &mut current["globals"],
        &before["globals"],
        &after["globals"],
    );
    let rows_of = |workspace: &Value, list: &str, id: Option<&str>| {
        by_id(workspace, list, id).map_or(Value::Null, |item| item["variables"].clone())
    };
    if let Some(environment) = environment_mut(current, environment_id) {
        changed |= merge_rows(
            &mut environment["variables"],
            &rows_of(before, "environments", environment_id),
            &rows_of(after, "environments", environment_id),
        );
    }
    if let Some(collection) = collection_mut(current, collection_id) {
        changed |= merge_rows(
            &mut collection["variables"],
            &rows_of(before, "collections", collection_id),
            &rows_of(after, "collections", collection_id),
        );
    }
    changed
}

fn merge_rows(current: &mut Value, before: &Value, after: &Value) -> bool {
    if before == after {
        return false;
    }
    fn find<'a>(rows: &'a Value, key: &Value) -> Option<&'a Value> {
        rows.as_array()?.iter().find(|row| row["key"] == *key)
    }
    let mut keys: Vec<Value> = Vec::new();
    for rows in [before, after] {
        for row in rows.as_array().into_iter().flatten() {
            if !keys.contains(&row["key"]) {
                keys.push(row["key"].clone());
            }
        }
    }
    let mut output = current.as_array().cloned().unwrap_or_default();
    let mut changed = false;
    for key in keys {
        let (old, new) = (find(before, &key), find(after, &key));
        if old == new || find(current, &key) != old {
            continue;
        }
        let at = output.iter().position(|row| row["key"] == key);
        match (at, new) {
            (Some(at), Some(new)) => output[at] = new.clone(),
            (Some(at), None) => {
                output.remove(at);
            }
            (None, Some(new)) => output.push(new.clone()),
            (None, None) => continue,
        }
        changed = true;
    }
    if changed {
        *current = Value::Array(output);
    }
    changed
}

fn token_variable(workspace: &Value, environment_id: Option<&str>, name: &str) -> Option<String> {
    let environment = by_id(workspace, "environments", environment_id);
    [
        environment.and_then(|item| item.get("variables")),
        workspace.get("globals"),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_array)
    .flatten()
    .find(|row| row["key"].as_str() == Some(name))
    .and_then(|row| row["currentValue"].as_str())
    .filter(|value| !value.is_empty())
    .map(str::to_owned)
}

/// Every secret a send can reach: the request, what it resolves to and its scopes. History is
/// masked with these even when the answer does not come back with its own list.
pub fn send_secrets(
    request: &Value,
    workspace: &Value,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
) -> Vec<String> {
    let mut secrets = resolve_request(
        request,
        workspace,
        collection_id,
        environment_id,
        &BTreeMap::new(),
    )
    .secrets;
    secrets.extend(request_secrets(request));
    secrets.extend(scope_secrets(workspace, environment_id));
    secrets.retain(|secret| !secret.is_empty());
    secrets.sort();
    secrets.dedup();
    secrets
}

fn scope_secrets(workspace: &Value, environment_id: Option<&str>) -> Vec<String> {
    let environment = by_id(workspace, "environments", environment_id);
    [
        environment.and_then(|item| item.get("variables")),
        workspace.get("globals"),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_array)
    .flatten()
    .filter(|row| row["type"] == "secret" || row["key"].as_str().is_some_and(secret_name))
    .map(|row| env_value(row).to_owned())
    .collect()
}

/// Fetches the OAuth token of `request` and writes it into the environment, or the globals.
/// Returns the token's lifetime in seconds. Errors are masked.
pub fn fetch_workspace_token(
    request: &Value,
    workspace: &mut Value,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
) -> Result<Option<u64>, String> {
    let resolved = resolve_request(
        request,
        workspace,
        collection_id,
        environment_id,
        &BTreeMap::new(),
    );
    let auth = &resolved.request["auth"];
    if auth["type"] != "oauth2" {
        return Err("Request does not use OAuth 2.0".into());
    }
    let mut secrets = resolved.secrets;
    let environment = by_id(workspace, "environments", environment_id);
    let saved: Vec<Value> = [
        environment.and_then(|item| item.get("variables")),
        workspace.get("globals"),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_array)
    .flatten()
    .cloned()
    .collect();
    let fields = oauth_fields(auth, &saved)?;
    secrets.extend(fields.iter().map(|(_, value)| value.clone()));
    let url = auth["tokenUrl"].as_str().unwrap_or("");
    let host = url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default();
    let setting = request["settings"]["verifySsl"].as_str().unwrap_or("auto");
    let verify = setting == "on"
        || setting != "off" && !["localhost", "127.0.0.1", "[::1]", "::1"].contains(&host.as_str());
    let timeout = request["settings"]["timeoutMs"].as_u64().unwrap_or(30_000);
    let token = crate::oauth::request_token(url, &fields, verify, timeout)
        .map_err(|error| mask_text(&error, &secrets))?;
    let access = token["access_token"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or("OAuth provider returned invalid token fields")?;
    let expires = token["expires_in"].as_u64().filter(|value| *value > 0);
    let name = auth["tokenVariable"].as_str().unwrap_or("").to_owned();
    let mut saved = vec![(name.clone(), access.to_owned(), "secret")];
    if let Some(refresh) = token["refresh_token"].as_str().filter(|v| !v.is_empty()) {
        saved.push((
            format!("{name}_refresh_token"),
            refresh.to_owned(),
            "secret",
        ));
    }
    if let Some(seconds) = expires {
        let at = now_ms()
            .saturating_add(seconds.saturating_mul(1000))
            .saturating_sub(30_000);
        saved.push((format!("{name}_expires_at"), at.to_string(), "default"));
    }
    let rows = match environment_mut(workspace, environment_id) {
        Some(environment) => &mut environment["variables"],
        None => &mut workspace["globals"],
    };
    let mut output = rows.as_array().cloned().unwrap_or_default();
    for (key, value, kind) in saved {
        let row =
            json!({"key":key,"currentValue":value,"sharedValue":"","type":kind,"enabled":true});
        match output.iter_mut().find(|old| old["key"] == row["key"]) {
            Some(old) => *old = row,
            None => output.push(row),
        }
    }
    *rows = Value::Array(output);
    Ok(expires)
}

/// A WebSocket address with its handshake headers, and what to hide from the message log.
pub struct Socket {
    /// Address with variables, parameters and query authorization filled in.
    pub url: String,
    /// Handshake headers.
    pub headers: Vec<(String, String)>,
    /// Values that must stay hidden.
    pub secrets: Vec<String>,
    /// Certificate rule and handshake timeout of the request.
    pub options: SocketOptions,
}

/// Fills a WebSocket request as a send would.
pub fn prepare_socket(
    request: &Value,
    workspace: &Value,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
    cookies: &[Cookie],
) -> Result<Socket, String> {
    let resolved = resolve_request(
        request,
        workspace,
        collection_id,
        environment_id,
        &BTreeMap::new(),
    );
    let request = resolved.request;
    let mut secrets = resolved.secrets;
    let params = request["params"].as_array().cloned().unwrap_or_default();
    let mut url = ws_url_with_params(request["url"].as_str().unwrap_or(""), &params)
        .map_err(|error| mask_text(&error, &secrets))?;
    let mut headers = BTreeMap::new();
    for row in request["headers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["enabled"] != false)
    {
        if let (Some(key), Some(value)) = (row["key"].as_str(), row["value"].as_str()) {
            headers.insert(key.to_ascii_lowercase(), value.to_owned());
        }
    }
    let mut auth = request["auth"].clone();
    if auth["type"] == "oauth2" {
        let name = auth["tokenVariable"].as_str().unwrap_or("");
        let token = token_variable(workspace, environment_id, name)
            .ok_or("Fetch the OAuth access token before connecting the WebSocket.")?;
        secrets.push(token.clone());
        auth = json!({"type":"bearer","token":token});
    }
    if !auth.is_null() {
        apply_auth(&auth, &mut url, &mut headers).map_err(|error| mask_text(&error, &secrets))?;
    }
    if request["settings"]["useCookieJar"].as_bool() != Some(false)
        && !headers.contains_key("cookie")
    {
        let http = url
            .replacen("ws://", "http://", 1)
            .replacen("wss://", "https://", 1);
        let jar = cookies_for(&http, cookies, i64::try_from(now_ms()).unwrap_or(i64::MAX));
        if !jar.is_empty() {
            headers.insert("cookie".into(), jar);
        }
    }
    secrets.extend(cookies.iter().map(|cookie| cookie.value.clone()));
    let loopback = url::Url::parse(&url)
        .is_ok_and(|parsed| matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")));
    let options = SocketOptions {
        verify: match request["settings"]["verifySsl"].as_str().unwrap_or("auto") {
            "on" => true,
            "auto" => !loopback,
            _ => false,
        },
        timeout_ms: request["settings"]["timeoutMs"].as_u64().unwrap_or(30_000),
    };
    Ok(Socket {
        options,
        url,
        headers: headers.into_iter().collect(),
        secrets,
    })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}
