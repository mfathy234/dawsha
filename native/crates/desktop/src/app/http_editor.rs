//! Selects requests and validates the request editor contents.

use super::http::{HttpState, RequestSection};
use dawsha_editor::Language;
use serde_json::Value;

/// Returns ids and workspace data for the current selection.
pub(super) fn selected(state: &HttpState) -> Option<(&Value, &str, &str)> {
    Some((
        state.workspace.as_ref()?,
        state.collection_id.as_deref()?,
        state.request_id.as_deref()?,
    ))
}

/// Selects the first request in the selected collection, when one exists.
pub(super) fn select_first_request(state: &mut HttpState) {
    let Some(collection) = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
            })
        })
    else {
        state.request_id = None;
        state.request_is_new = true;
        state.request_tab_id = Some(new_draft_id());
        state.request_name = "New request".to_owned();
        state.request_url.clear();
        state.request_method = "GET".to_owned();
        state.request_kind = "http".to_owned();
        state.header_count = 0;
        state.response = None;
        state.editor = crate::app::http::Held::with_text(
            r#"{"id":"draft","name":"New request","method":"GET","url":"","params":[],"headers":[],"auth":{"type":"inherit"},"body":{"type":"none","raw":""},"settings":{}}"#,
        );
        state.request_tab = RequestSection::Params;
        if let Some(id) = &state.request_tab_id {
            state.open_requests.push(id.clone());
        }
        select_section(state);
        state.script_editor = Default::default();
        return;
    };
    let id = if collection.get("order").and_then(Value::as_array).is_some() {
        match dawsha_http::ordered_requests(collection, None) {
            Ok(ids) => ids.first().cloned(),
            Err(error) => {
                state.error = Some(error);
                return;
            }
        }
    } else {
        collection
            .get("requests")
            .and_then(Value::as_object)
            .and_then(|items| items.keys().next())
            .cloned()
    };
    if let Some(id) = id {
        select_request(state, &id);
    } else {
        state.request_id = None;
        state.request_is_new = true;
        state.request_tab_id = Some(new_draft_id());
        state.request_name = "New request".to_owned();
        state.request_url.clear();
        state.request_method = "GET".to_owned();
        state.request_kind = "http".to_owned();
        state.header_count = 0;
        state.response = None;
        state.editor = crate::app::http::Held::with_text(
            r#"{"id":"draft","name":"New request","method":"GET","url":"","params":[],"headers":[],"auth":{"type":"inherit"},"body":{"type":"none","raw":""},"settings":{}}"#,
        );
        state.request_tab = RequestSection::Params;
        if let Some(id) = &state.request_tab_id {
            state.open_requests.push(id.clone());
        }
        select_section(state);
        state.script_editor = Default::default();
    }
}

fn new_draft_id() -> String {
    format!(
        "draft-{}-{}",
        std::process::id(),
        crate::services_ui::now_millis()
    )
}

/// Loads one request into the JSON editor.
pub(super) fn select_request(state: &mut HttpState, id: &str) {
    if let Some(tab) = state.request_tabs.get(id).cloned() {
        state.collection_id = Some(tab.collection_id.clone());
        state.request_id = (!tab.is_new).then(|| id.to_owned());
        state.request_tab_id = Some(id.to_owned());
        state.request_is_new = tab.is_new;
        state.editor = crate::app::http::Held::with_text(&tab.editor_text);
        state.request_tab = tab.section;
        select_section(state);
        state.script_phase = tab.script_phase;
        set_script(state, &tab.script_text);
        state.response = tab.response.clone();
        state.response_tab = tab.response_tab;
        state.response_raw = tab.response_raw;
        state.request_is_dirty = tab.dirty;
        sync_header(state);
        select_section(state);
        refresh_variables(state);
        return;
    }
    state.request_is_new = false;
    state.request_id = Some(id.to_owned());
    state.request_tab_id = Some(id.to_owned());
    let request = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
            })
        })
        .and_then(|collection| collection.get("requests"))
        .and_then(|items| items.get(id));
    state.editor = crate::app::http::Held::with_text(
        &request.map_or_else(|| "{}".to_owned(), |value| value.to_string()),
    );
    if let Some(request) = request {
        state.header_count = request
            .get("headers")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        state.request_name = request
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("New request")
            .to_owned();
        state.request_url = request
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        state.request_method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("GET")
            .to_owned();
        state.request_kind = request
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("http")
            .to_owned();
    } else {
        state.request_name = "New request".to_owned();
        state.request_url.clear();
        state.request_method = "GET".to_owned();
        state.request_kind = "http".to_owned();
    }
    if !state.open_requests.iter().any(|open| open == id) {
        state.open_requests.push(id.to_owned());
    }
    state.request_is_dirty = false;
    refresh_variables(state);
    state.request_tab = RequestSection::Params;
    select_section(state);
    select_script(state);
}

/// Refreshes the variable names the address and tables colour as defined.
pub(super) fn refresh_variables(state: &mut HttpState) {
    let mut names = Vec::new();
    if let Some(workspace) = state.workspace.as_ref() {
        collect_variable_names(&mut names, workspace.get("globals"));
        let collection = workspace
            .get("collections")
            .and_then(Value::as_array)
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item["id"].as_str() == state.collection_id.as_deref())
            });
        if let Some(collection) = collection {
            collect_variable_names(&mut names, collection.get("variables"));
        }
        let active = workspace.get("activeEnvironmentId").and_then(Value::as_str);
        let environment = workspace
            .get("environments")
            .and_then(Value::as_array)
            .and_then(|items| items.iter().find(|item| item["id"].as_str() == active));
        if let Some(environment) = environment {
            collect_variable_names(&mut names, environment.get("variables"));
        }
    }
    state.known_variables = names;
}

fn collect_variable_names(names: &mut Vec<String>, variables: Option<&Value>) {
    for variable in variables.and_then(Value::as_array).into_iter().flatten() {
        if variable.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        if let Some(name) = variable.get("key").and_then(Value::as_str) {
            names.push(name.to_owned());
        }
    }
}

/// Writes what the section and script editors hold into the request document, so the document
/// is never behind the screen when another tab or section is opened.
pub(super) fn commit_section(state: &mut HttpState) {
    match edited_request(state) {
        Ok(request) => state.editor = crate::app::http::Held::with_text(&request.to_string()),
        Err(error) => state.error = Some(error),
    }
}

/// Moves a query string typed or stored in the address into the params table, as Enter does.
pub(super) fn split_url_query(state: &mut HttpState) -> bool {
    let Some((base, query)) = state.request_url.split_once('?') else {
        return false;
    };
    let base = base.to_owned();
    let added: Vec<Value> = url::form_urlencoded::parse(query.replace('+', "%2B").as_bytes())
        .filter(|(key, value)| !key.is_empty() || !value.is_empty())
        .map(|(key, value)| {
            serde_json::json!({"key":key,"value":value,"description":"","enabled":true})
        })
        .collect();
    let Ok(mut request) = serde_json::from_str::<Value>(&state.editor.text()) else {
        return false;
    };
    let mut params = request
        .get("params")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    params.extend(added);
    request["params"] = Value::Array(params);
    request["url"] = Value::String(base.clone());
    state.request_url = base;
    state.editor = crate::app::http::Held::with_text(&request.to_string());
    true
}

/// Keeps the path variables table in step with the `:name` parts of the address.
pub(super) fn sync_path_variables(state: &mut HttpState) {
    let Ok(mut request) = serde_json::from_str::<Value>(&state.editor.text()) else {
        return;
    };
    let existing = request
        .get("pathVariables")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let rows: Vec<Value> = path_variable_names(&state.request_url)
        .into_iter()
        .map(|name| {
            existing
                .iter()
                .find(|row| row["key"].as_str() == Some(name.as_str()))
                .cloned()
                .unwrap_or_else(|| serde_json::json!({"key":name,"value":"","enabled":true}))
        })
        .collect();
    if rows == existing {
        return;
    }
    request["pathVariables"] = Value::Array(rows);
    state.editor = crate::app::http::Held::with_text(&request.to_string());
}

fn path_variable_names(url: &str) -> Vec<String> {
    let after_host = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest.find('/').map_or("", |at| &rest[at..]));
    let path = after_host.split('?').next().unwrap_or("");
    let mut names: Vec<String> = Vec::new();
    for segment in path.split('/').skip(1) {
        let Some(rest) = segment.strip_prefix(':') else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let starts = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
        if starts && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Stores the active request tab before another tab is activated.
pub(super) fn store_active_tab(state: &mut HttpState) {
    let (Some(id), Some(collection_id)) =
        (state.request_tab_id.clone(), state.collection_id.clone())
    else {
        return;
    };
    state.request_tabs.insert(
        id,
        super::http::RequestTabState {
            collection_id,
            is_new: state.request_is_new,
            editor_text: state.editor.text(),
            section: state.request_tab,
            section_text: state.section_editor.text(),
            script_text: state.script_editor.text(),
            script_phase: state.script_phase,
            response: state.response.clone(),
            response_tab: state.response_tab,
            response_raw: state.response_raw,
            dirty: state.request_is_dirty,
        },
    );
}

fn sync_header(state: &mut HttpState) {
    let Ok(request) = serde_json::from_str::<Value>(&state.editor.text()) else {
        return;
    };
    state.request_name = request
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("New request")
        .to_owned();
    state.request_url = request
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    state.request_method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .to_owned();
    state.request_kind = request
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("http")
        .to_owned();
    state.header_count = request
        .get("headers")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
}

/// Loads the selected request section into its editor.
pub(super) fn select_section(state: &mut HttpState) {
    let Ok(request) = serde_json::from_str::<Value>(&state.editor.text()) else {
        state.section_editor = crate::app::http::Held::new();
        return;
    };
    let section = match state.request_tab {
        RequestSection::Params => serde_json::json!({
            "params": request.get("params").cloned().unwrap_or_else(|| serde_json::json!([])),
            "pathVariables": request.get("pathVariables").cloned().unwrap_or_else(|| serde_json::json!([]))
        }),
        RequestSection::Authorization => request.get("auth").cloned().unwrap_or(Value::Null),
        RequestSection::Headers => request
            .get("headers")
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
        RequestSection::Body => request.get("body").cloned().unwrap_or(Value::Null),
        RequestSection::Scripts => request
            .get("scripts")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({})),
        RequestSection::Settings => request
            .get("settings")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({})),
        RequestSection::History => Value::Null,
    };
    let bulk = state.request_tab == RequestSection::Params && state.params_bulk_edit;
    let shown = if bulk {
        super::http::bulk_params(section["params"].as_array().map_or(&[][..], Vec::as_slice))
    } else {
        section.to_string()
    };
    state.section_editor = crate::app::http::Held::with_text(&shown);
    if bulk {
        state.bulk_editor = iced::widget::text_editor::Content::with_text(&shown);
    }
    sync_body_editors(state);
    if state.request_tab == RequestSection::Headers {
        state.header_count = section.as_array().map_or(0, Vec::len);
    }
}

/// Refreshes multiline body editors from the active structured body section.
pub(super) fn sync_body_editors(state: &mut HttpState) {
    if state.request_tab != RequestSection::Body {
        return;
    }
    let Ok(body) = serde_json::from_str::<Value>(&state.section_editor.text()) else {
        return;
    };
    let text = body
        .get("text")
        .and_then(Value::as_str)
        .or_else(|| body.get("raw").and_then(Value::as_str))
        .unwrap_or("");
    let language = match body.get("language").and_then(Value::as_str) {
        Some("json") | None => Language::Json,
        Some("javascript") => Language::JavaScript,
        Some("html") => Language::Html,
        Some("xml") => Language::Xml,
        Some(_) => Language::Plain,
    };
    let key = code_key(state, "body");
    state.body_editor.set(key, language, text);
    let key = code_key(state, "query");
    let query = body.get("query").and_then(Value::as_str).unwrap_or("");
    state.graphql_editor.set(key, Language::GraphQl, query);
    let key = code_key(state, "variables");
    let variables = body
        .get("variables")
        .and_then(Value::as_str)
        .unwrap_or("{}");
    state
        .graphql_variables_editor
        .set(key, Language::Json, variables);
}

/// Names one editor's text, so that another request never shares its undo history.
fn code_key(state: &HttpState, part: &str) -> String {
    format!(
        "{:?}|{:?}|{:?}|{part}",
        state.owner, state.collection_id, state.request_tab_id
    )
}

fn set_script(state: &mut HttpState, script: &str) {
    let part = if state.script_phase { "pre" } else { "post" };
    let key = code_key(state, part);
    state.script_editor.set(key, Language::JavaScript, script);
}

/// Loads the active script phase into the JavaScript editor.
pub(super) fn select_script(state: &mut HttpState) {
    let key = if state.script_phase {
        "preRequest"
    } else {
        "postResponse"
    };
    let script = serde_json::from_str::<Value>(&state.editor.text())
        .ok()
        .and_then(|request| request["scripts"][key].as_str().map(str::to_owned))
        .unwrap_or_default();
    set_script(state, &script);
}

#[path = "http_editor_save.rs"]
mod editor_save;
pub(in crate::app) use editor_save::edited_request;
