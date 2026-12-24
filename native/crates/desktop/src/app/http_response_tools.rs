//! What the response pane offers besides reading: search and `$.path`, folding, the tests filter, the hint under
//! a failed send and keeping a response as an example of its request.

use super::HttpState;
use crate::app::App;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TestFilter {
    #[default]
    All,
    Passed,
    Failed,
}

/// The reading tools of the shown response.
#[derive(Default)]
pub struct ResponseTools {
    pub search: String,
    pub tests: TestFilter,
    /// Folded lines, by index.
    pub folds: HashSet<usize>,
    /// What a failed send suggests doing.
    pub hint: String,
    hinted: String,
}

/// The line that closes the block each line opens, for indented JSON.
pub(in crate::app) fn fold_ends(lines: &[&str]) -> Vec<Option<usize>> {
    let mut ends = vec![None; lines.len()];
    let mut open: Vec<usize> = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let text = line.trim();
        if text.starts_with(['}', ']']) {
            if let Some(from) = open.pop() {
                ends[from] = Some(at);
            }
        }
        if text.ends_with(['{', '[']) {
            open.push(at);
        }
    }
    ends
}

/// The value a `$.items[1]["a b"]` query points at.
pub fn query_path<'a>(value: &'a Value, query: &str) -> Option<&'a Value> {
    let mut rest = query.trim().strip_prefix('$')?;
    let mut found = value;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('.') {
            let end = after.find(['.', '[']).unwrap_or(after.len());
            found = found.get(&after[..end])?;
            rest = &after[end..];
        } else {
            let after = rest.strip_prefix('[')?;
            let end = after.find(']')?;
            let key = &after[..end];
            found = match key.parse::<usize>() {
                Ok(index) => found.get(index)?,
                Err(_) => found.get(key.trim_matches(['"', '\'']))?,
            };
            rest = &after[end + 1..];
        }
    }
    Some(found)
}

pub(in crate::app) fn variable_names(text: &str, names: &mut Vec<String>) {
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let Some(end) = rest[start + 2..].find("}}") else {
            return;
        };
        let name = rest[start + 2..start + 2 + end].trim().to_owned();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
        rest = &rest[start + 2 + end + 2..];
    }
}

/// The names the open request uses: in the address, the headers that are sent and the body.
pub(in crate::app) fn request_variables(state: &HttpState) -> Vec<String> {
    let mut names = Vec::new();
    variable_names(&state.request_url, &mut names);
    let Ok(request) = crate::app::http_editor::edited_request(state) else {
        return names;
    };
    let sent = |rows: &Value| {
        rows.as_array()
            .into_iter()
            .flatten()
            .filter(|row| row["enabled"] != false)
            .cloned()
            .collect::<Vec<_>>()
    };
    for header in sent(&request["headers"]) {
        for field in ["key", "value"] {
            variable_names(header[field].as_str().unwrap_or(""), &mut names);
        }
    }
    let body = &request["body"];
    match body["type"].as_str() {
        None | Some("none" | "binary") => {}
        Some("form" | "urlencoded") => {
            for row in sent(&body["fields"]) {
                variable_names(row["value"].as_str().unwrap_or(""), &mut names);
            }
        }
        Some(_) => {
            for field in ["text", "query", "variables"] {
                variable_names(body[field].as_str().unwrap_or(""), &mut names);
            }
        }
    }
    names
}

fn hint(state: &HttpState, error: &str) -> String {
    let code = dawsha_http::agent::failure_code(error);
    if code == "cancelled" {
        return String::new();
    }
    let (Ok(request), Some(workspace)) = (
        crate::app::http_editor::edited_request(state),
        state.workspace.as_ref(),
    ) else {
        return "Open the console for the full exchange.".to_owned();
    };
    let environment = workspace["activeEnvironmentId"].as_str();
    let environment_name = workspace["environments"]
        .as_array()
        .and_then(|all| all.iter().find(|e| e["id"].as_str() == environment))
        .and_then(|e| e["name"].as_str());
    let resolved = dawsha_http::resolve_request(
        &request,
        workspace,
        state.collection_id.as_deref(),
        environment,
        &BTreeMap::new(),
    );
    let url = resolved.request["url"].as_str().unwrap_or("");
    let mut unresolved = Vec::new();
    variable_names(url, &mut unresolved);
    for header in resolved.request["headers"].as_array().into_iter().flatten() {
        if header["enabled"] != false {
            variable_names(header["value"].as_str().unwrap_or(""), &mut unresolved);
        }
    }
    if !unresolved.is_empty() {
        let names: Vec<String> = unresolved.iter().map(|n| format!("{{{{{n}}}}}")).collect();
        let place = environment_name.map_or_else(
            || {
                "any environment, the globals or the collection (no environment is selected)"
                    .to_owned()
            },
            |name| format!("the {name} environment, the globals or the collection"),
        );
        let verb = if names.len() == 1 { "is" } else { "are" };
        return format!("{} {verb} not defined in {place}.", names.join(", "));
    }
    let uses = request["url"]
        .as_str()
        .is_some_and(|url| url.contains("{{"));
    let line = match environment_name {
        _ if !uses => String::new(),
        Some(name) => format!(" The active environment is {name}."),
        None => " No environment is selected.".to_owned(),
    };
    let authority = url
        .split_once("://")
        .map(|(scheme, rest)| {
            let host = rest.split(['/', '?', '#']).next().unwrap_or("");
            let host = host.rsplit('@').next().unwrap_or(host);
            match host.rsplit_once(':') {
                Some(_) => host.to_owned(),
                None if scheme == "https" || scheme == "wss" => format!("{host}:443"),
                None => format!("{host}:80"),
            }
        })
        .filter(|host| !host.starts_with(':'));
    let host = authority
        .as_deref()
        .and_then(|a| a.rsplit_once(':'))
        .map(|(host, _)| host.to_owned());
    let text = match code {
        "connection_refused" => format!(
            "{} Is the API running?",
            authority.as_deref().map_or_else(
                || "Nothing is answering at that address.".to_owned(),
                |a| format!("Nothing is answering on {a}.")
            )
        ),
        "dns" => format!(
            "{} Check the spelling and your network.",
            host.map_or_else(
                || "Could not find that host.".to_owned(),
                |h| format!("Could not find {h}.")
            )
        ),
        "tls" => format!(
            "The server's certificate was not accepted{}. If you trust it, turn off Verify SSL certificates in this request's Settings tab.",
            host.map_or_else(String::new, |h| format!(" for {h}"))
        ),
        "timeout" => {
            "No answer in time. Raise the Timeout in this request's Settings tab if the server is slow."
                .to_owned()
        }
        _ => "Open the console for the full exchange.".to_owned(),
    };
    format!("{text}{line}")
}

/// Keeps the hint of the shown failure.
pub(in crate::app) fn refresh(state: &mut HttpState) {
    let error = state
        .response
        .as_ref()
        .and_then(|response| response["error"].as_str())
        .unwrap_or("")
        .to_owned();
    if error != state.tools.hinted {
        state.tools.hint = if error.is_empty() {
            String::new()
        } else {
            hint(state, &error)
        };
        state.tools.hinted = error;
    }
}

/// Keeps the shown response as an example of the request, with its secrets hidden: examples are saved in the
/// project's files.
pub(super) fn save_example(app: &mut App) {
    let Some(response) = app
        .http
        .response
        .clone()
        .filter(|r| r.get("error").is_none())
    else {
        return;
    };
    let mut request = match crate::app::http_editor::edited_request(&app.http) {
        Ok(request) => request,
        Err(why) => {
            app.http.error = Some(format!("Example not saved. {why}"));
            return;
        }
    };
    let Some(workspace) = app.http.workspace.as_ref() else {
        return;
    };
    let resolved = dawsha_http::resolve_request(
        &request,
        workspace,
        app.http.collection_id.as_deref(),
        workspace["activeEnvironmentId"].as_str(),
        &BTreeMap::new(),
    );
    let mut secrets = resolved.secrets;
    secrets.extend(dawsha_http::request_secrets(&resolved.request));
    secrets.extend(
        app.http
            .cookies
            .iter()
            .filter_map(|c| c["value"].as_str().map(str::to_owned)),
    );
    secrets.extend(
        response["cookies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|cookie| cookie["value"].as_str().map(str::to_owned)),
    );
    let headers: Vec<Value> = response["headers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|header| {
            let key = header["key"].as_str().unwrap_or("");
            let value = header["value"].as_str().unwrap_or("");
            let value = if key.eq_ignore_ascii_case("set-cookie") || dawsha_http::secret_name(key) {
                "\u{2022}\u{2022}\u{2022}\u{2022}".to_owned()
            } else {
                dawsha_http::mask_text(value, &secrets)
            };
            json!({"key": key, "value": value, "enabled": true})
        })
        .collect();
    let status = response["status"].as_u64().unwrap_or(200);
    let name = format!("{status} {}", response["statusText"].as_str().unwrap_or(""))
        .trim()
        .to_owned();
    let body = dawsha_http::mask_text(response["bodyText"].as_str().unwrap_or(""), &secrets);
    let example = json!({"id": super::http_collections::fresh_id("example"), "name": name,
        "status": status, "headers": headers, "body": body});
    if !request["examples"].is_array() {
        request["examples"] = json!([]);
    }
    if let Some(examples) = request["examples"].as_array_mut() {
        examples.push(example);
    }
    app.http.editor = crate::app::http::Held::with_text(&request.to_string());
    app.http.request_is_dirty = true;
    app.http.notice = Some(format!(
        "Saved as example \"{name}\". Save the request to keep it."
    ));
}
