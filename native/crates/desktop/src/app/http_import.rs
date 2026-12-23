//! Postman and cURL coming in, collections and response bodies going out.

use super::http_collections::fresh_id;
use super::http_persistence::save_workspace;
use super::{HttpMenu, HttpMsg};
use crate::app::{App, Msg};
use iced::widget::text_editor;
use iced::Task;
use serde_json::{json, Map, Value};

const IMPORT_MAX: u64 = 20 * 1024 * 1024;

/// Asks for a Postman file and reads it away from the window.
pub(super) fn pick(app: &mut App, format: &'static str) -> Task<Msg> {
    app.http.menu = None;
    Task::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Import HTTP requests")
                .add_filter("JSON", &["json"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            let path = file.path().to_path_buf();
            std::thread::spawn(move || {
                let unreadable = |_| "The file could not be read.".to_owned();
                if std::fs::metadata(&path).map_err(unreadable)?.len() > IMPORT_MAX {
                    return Err("The file is too large to import.".to_owned());
                }
                let text = std::fs::read_to_string(&path).map_err(unreadable)?;
                let found = dawsha_http::import_postman(format, &text)?;
                Ok(Some(json!({
                    "collections": found.collections,
                    "environments": found.environments,
                    "globals": found.globals,
                    "moved": found.moved,
                })))
            })
            .join()
            .unwrap_or_else(|_| Err("The import worker stopped unexpectedly.".to_owned()))
        },
        |result| Msg::Http(HttpMsg::ImportedFile(result)),
    )
}

/// Gives each imported secret a name of its own, so it cannot take the place of one already saved.
fn rename_secrets(found: &mut Value) {
    let prefix = format!(
        "import_{}_",
        dawsha_http::fresh_import_id().replace('-', "")
    );
    let mut names = Vec::new();
    for row in found["globals"].as_array_mut().into_iter().flatten() {
        if row["type"] == "secret" {
            if let Some(key) = row["key"].as_str().map(str::to_owned) {
                row["key"] = Value::String(format!("{prefix}{key}"));
                names.push(key);
            }
        }
    }
    let mut collections = found["collections"].to_string();
    for key in names {
        collections =
            collections.replace(&format!("{{{{{key}}}}}"), &format!("{{{{{prefix}{key}}}}}"));
    }
    if let Ok(renamed) = serde_json::from_str(&collections) {
        found["collections"] = renamed;
    }
}

pub(super) fn imported(app: &mut App, result: Result<Option<Value>, String>) -> Task<Msg> {
    let mut found = match result {
        Ok(Some(found)) => found,
        Ok(None) => return Task::none(),
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    let Some(workspace) = app.http.workspace.as_mut() else {
        app.http.error = Some("Load the HTTP workspace before importing.".to_owned());
        return Task::none();
    };
    rename_secrets(&mut found);
    let take = |found: &mut Value, key: &str| match found[key].take() {
        Value::Array(items) => items,
        _ => Vec::new(),
    };
    let collections = take(&mut found, "collections");
    let environments = take(&mut found, "environments");
    let globals = take(&mut found, "globals");
    let count = |item: &Value| item["requests"].as_object().map_or(0, Map::len);
    let requests: usize = collections.iter().map(count).sum();
    let (made, added) = (collections.len(), environments.len());
    let scripted = collections.iter().any(|collection| {
        let text = collection.to_string();
        ["preRequest", "postResponse"].iter().any(|key| {
            text.matches(&format!("\"{key}\":\"")).count()
                > text.matches(&format!("\"{key}\":\"\"")).count()
        })
    });
    for (list, items) in [("collections", collections), ("environments", environments)] {
        if !workspace[list].is_array() {
            workspace[list] = json!([]);
        }
        if let Some(rows) = workspace[list].as_array_mut() {
            rows.extend(items);
        }
    }
    if !workspace["globals"].is_array() {
        workspace["globals"] = json!([]);
    }
    if let Some(rows) = workspace["globals"].as_array_mut() {
        for row in globals {
            if !rows.iter().any(|old| old["key"] == row["key"]) {
                rows.push(row);
            }
        }
    }
    let moved = found["moved"].as_u64().unwrap_or(0);
    let mut notice =
        format!("Imported {made} collections, {requests} requests, {added} environments.");
    if moved > 0 {
        notice.push_str(&format!(" {moved} secrets were stored on this computer."));
    }
    if scripted {
        notice.push_str(
            " Imported scripts are skipped until this collection is trusted on this machine.",
        );
    }
    app.http.notice = Some(notice);
    app.http.error = None;
    save_workspace(app)
}

/// Stores the credentials of a cURL command as secret globals of this workspace.
fn install(workspace: &mut Value, request: &mut Value, secrets: &Map<String, Value>) {
    let mut text = request.to_string();
    let prefix = format!("curl_{}_", dawsha_http::fresh_import_id().replace('-', ""));
    if !workspace["globals"].is_array() {
        workspace["globals"] = json!([]);
    }
    for (key, value) in secrets {
        let unique = format!("{prefix}{key}");
        text = text.replace(&format!("{{{{{key}}}}}"), &format!("{{{{{unique}}}}}"));
        if let Some(rows) = workspace["globals"].as_array_mut() {
            rows.push(json!({"key":unique,"type":"secret","sharedValue":"",
                "currentValue":value,"enabled":true}));
        }
    }
    if let Ok(renamed) = serde_json::from_str(&text) {
        *request = renamed;
    }
}

/// A parsed cURL file becomes a new request of the open collection.
pub(super) fn imported_curl(app: &mut App, result: Result<Option<Value>, String>) -> Task<Msg> {
    let mut found = match result {
        Ok(Some(found)) => found,
        Ok(None) => return Task::none(),
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    let Some(workspace) = app.http.workspace.as_mut() else {
        app.http.error = Some("Load the HTTP workspace before importing a request.".to_owned());
        return Task::none();
    };
    let mut request = found["request"].take();
    let secrets = found["secrets"].as_object().cloned().unwrap_or_default();
    install(workspace, &mut request, &secrets);
    let Some(collections) = workspace["collections"].as_array_mut() else {
        app.http.error = Some("The HTTP workspace collections are invalid.".to_owned());
        return Task::none();
    };
    let collection_id = if let Some(id) = app.http.collection_id.clone() {
        id
    } else {
        let id = fresh_id("collection");
        collections.push(json!({"id":id,"name":"Imported requests","auth":{"type":"inherit"},"variables":[],"order":[],"folders":{},"requests":{}}));
        app.http.collection_id = Some(id.clone());
        id
    };
    let Some(collection) = collections
        .iter_mut()
        .find(|item| item["id"] == collection_id.as_str())
    else {
        app.http.error = Some("The selected collection was not found.".to_owned());
        return Task::none();
    };
    let request_id = fresh_id("request");
    request["id"] = Value::String(request_id.clone());
    if let Err(error) = dawsha_http::save_request(collection, None, request.clone()) {
        app.http.error = Some(error);
        return Task::none();
    }
    crate::app::http_editor::store_active_tab(&mut app.http);
    crate::app::http_editor::select_request(&mut app.http, &request_id);
    app.http.menu = None;
    app.http.error = None;
    save_workspace(app)
}

/// A cURL command pasted into the address bar fills the open request.
pub(super) fn paste(app: &mut App, text: &str) -> Option<Task<Msg>> {
    let start = text.trim_start();
    let word = start.split_whitespace().next()?;
    let curl = word.eq_ignore_ascii_case("curl") || word.eq_ignore_ascii_case("curl.exe");
    if !curl || start.len() == word.len() {
        return None;
    }
    let (mut parsed, secrets) = match dawsha_http::import_curl(start, true) {
        Ok(found) => found,
        Err(error) => {
            app.http.error = Some(error);
            return Some(Task::none());
        }
    };
    let mut request = serde_json::from_str::<Value>(&app.http.editor.text()).ok()?;
    let workspace = app.http.workspace.as_mut()?;
    let secrets = secrets
        .into_iter()
        .map(|(key, value)| (key, Value::String(value)))
        .collect();
    install(workspace, &mut parsed, &secrets);
    for field in [
        "kind",
        "method",
        "url",
        "params",
        "pathVariables",
        "headers",
        "body",
        "auth",
        "settings",
    ] {
        request[field] = parsed[field].take();
    }
    app.http.request_method = request["method"].as_str().unwrap_or("GET").to_owned();
    app.http.request_kind = request["kind"].as_str().unwrap_or("http").to_owned();
    app.http.request_url = request["url"].as_str().unwrap_or("").to_owned();
    app.http.header_count = request["headers"].as_array().map_or(0, Vec::len);
    app.http.editor = text_editor::Content::with_text(&request.to_string());
    app.http.request_is_dirty = true;
    app.http.error = None;
    crate::app::http_editor::select_section(&mut app.http);
    Some(save_workspace(app))
}

/// Writes one collection as a Postman file where the person chooses.
pub(super) fn export(app: &mut App, id: &str) -> Task<Msg> {
    if app.http.menu == Some(HttpMenu::Import) {
        app.http.menu = None;
    }
    let Some(workspace) = app.http.workspace.as_ref() else {
        return Task::none();
    };
    let Some(collection) = workspace["collections"]
        .as_array()
        .and_then(|all| all.iter().find(|item| item["id"] == id))
        .cloned()
    else {
        return Task::none();
    };
    let secrets = secret_values(workspace);
    Task::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Export HTTP collection")
                .set_file_name("collection.postman_collection.json")
                .add_filter("JSON", &["json"])
                .save_file()
                .await
            else {
                return Ok(None);
            };
            let path = file.path().to_path_buf();
            std::thread::spawn(move || {
                let document = dawsha_http::export_postman(&collection, &secrets);
                dawsha_http::atomic_json(&path, &document)
                    .map(|()| Some("Exported as a Postman v2.1 collection.".to_owned()))
            })
            .join()
            .unwrap_or_else(|_| Err("The export worker stopped unexpectedly.".to_owned()))
        },
        |result| Msg::Http(HttpMsg::FileSaved(result)),
    )
}

/// Every secret value of the workspace, to be hidden in what leaves it.
fn secret_values(workspace: &Value) -> Vec<String> {
    let rows = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let environments = rows(&workspace["environments"]);
    rows(&workspace["globals"])
        .into_iter()
        .chain(environments.iter().flat_map(|env| rows(&env["variables"])))
        .filter(|row| {
            row["type"] == "secret" || row["key"].as_str().is_some_and(dawsha_http::secret_name)
        })
        .filter_map(|row| {
            row["currentValue"]
                .as_str()
                .filter(|value| !value.is_empty())
                .or_else(|| row["sharedValue"].as_str())
                .map(str::to_owned)
        })
        .chain(
            workspace["storedSecrets"]
                .as_object()
                .into_iter()
                .flat_map(|stored| stored.values())
                .filter_map(Value::as_str)
                .map(str::to_owned),
        )
        .collect()
}

/// Writes the shown response body where the person chooses; the dialog asks before replacing.
pub(super) fn save_body(app: &App) -> Task<Msg> {
    let Some(response) = app.http.response.as_ref() else {
        return Task::none();
    };
    let kind = response["contentType"].as_str().unwrap_or("");
    let extension = [
        ("json", "json"),
        ("html", "html"),
        ("xml", "xml"),
        ("csv", "csv"),
    ]
    .iter()
    .find(|(part, _)| kind.contains(part))
    .map_or("txt", |(_, extension)| *extension);
    let name = format!("response.{extension}");
    let whole = response["bodyFile"].as_str().map(str::to_owned);
    let text = response["bodyText"].as_str().unwrap_or("").to_owned();
    Task::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Save response body")
                .set_file_name(name)
                .save_file()
                .await
            else {
                return Ok(None);
            };
            let path = file.path().to_path_buf();
            std::thread::spawn(move || {
                let written = match whole {
                    Some(from) if dawsha_core::local_path::is_local(from.as_ref()) => {
                        std::fs::copy(from, &path).map(|_| ())
                    }
                    Some(_) => return Err("That response file is not available.".to_owned()),
                    None => std::fs::write(&path, text),
                };
                written
                    .map(|()| Some("Response body saved.".to_owned()))
                    .map_err(|_| "The response body could not be saved.".to_owned())
            })
            .join()
            .unwrap_or_else(|_| Err("The save worker stopped unexpectedly.".to_owned()))
        },
        |result| Msg::Http(HttpMsg::FileSaved(result)),
    )
}
