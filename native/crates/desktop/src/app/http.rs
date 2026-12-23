//! HTTP workspace state and background actions for the native HTTP screen.
use iced::Task;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, MutexGuard};
#[path = "http_types.rs"]
mod http_types;
pub use http_types::*;

#[path = "http_update.rs"]
mod http_update;
pub(in crate::app) use http_update::update;
#[path = "http_code.rs"]
pub mod code;
#[path = "http_update_runtime.rs"]
mod http_update_runtime;
#[path = "http_update_tabs.rs"]
mod http_update_tabs;

/// Handles HTTP workspace keyboard shortcuts before terminal input receives them.
pub(super) fn key(app: &mut super::App, event: &iced::keyboard::Event) -> Option<Task<super::Msg>> {
    if let Some(task) = code::key(app, event) {
        return Some(task);
    }
    let iced::keyboard::Event::KeyPressed {
        key,
        modifiers,
        repeat,
        ..
    } = event
    else {
        return None;
    };
    if *repeat {
        return None;
    }
    if matches!(
        key,
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
    ) && app.http.sending
    {
        return Some(update(app, HttpMsg::CancelSend));
    }
    if !modifiers.control() {
        return None;
    }
    if modifiers.alt() {
        return match key {
            iced::keyboard::Key::Character(value) if value.eq_ignore_ascii_case("c") => {
                Some(update(app, HttpMsg::ToggleConsole))
            }
            iced::keyboard::Key::Character(value) if value.eq_ignore_ascii_case("k") => {
                Some(update(app, HttpMsg::ToggleCode))
            }
            _ => None,
        };
    }
    let action = match key {
        iced::keyboard::Key::Character(value) if value.eq_ignore_ascii_case("s") => HttpMsg::Save,
        iced::keyboard::Key::Character(value) if value.eq_ignore_ascii_case("t") => {
            HttpMsg::AddRequest
        }
        iced::keyboard::Key::Character(value) if value.eq_ignore_ascii_case("p") => {
            HttpMsg::Tree(tree_ops::TreeMsg::Find)
        }
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab) => {
            let open = &app.http.open_requests;
            let current = app.http.request_tab_id.as_ref()?;
            let at = open.iter().position(|id| id == current)?;
            let step = if modifiers.shift() { open.len() - 1 } else { 1 };
            HttpMsg::ActivateRequest(open[(at + step) % open.len()].clone())
        }
        iced::keyboard::Key::Character(value) if value.eq_ignore_ascii_case("w") => {
            HttpMsg::CloseRequest(app.http.request_tab_id.clone()?)
        }
        iced::keyboard::Key::Character(value)
            if value.eq_ignore_ascii_case("e") && app.http.page == HttpPage::Collections =>
        {
            HttpMsg::ToggleMenu(Some(HttpMenu::Environment))
        }
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => HttpMsg::Send,
        _ => return None,
    };
    Some(update(app, action))
}

#[path = "http_websocket.rs"]
mod http_websocket;
use http_websocket::connect_websocket;
pub use http_websocket::Socket;

pub(super) fn cookie_from_value(value: &Value) -> Option<dawsha_http::Cookie> {
    Some(dawsha_http::Cookie {
        name: value.get("name")?.as_str()?.to_owned(),
        value: value.get("value")?.as_str()?.to_owned(),
        domain: value.get("domain")?.as_str()?.to_owned(),
        path: value
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("/")
            .to_owned(),
        expires: value
            .get("expires")
            .and_then(Value::as_str)
            .map(str::to_owned),
        http_only: value
            .get("httpOnly")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        secure: value
            .get("secure")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn update_request_field(app: &mut super::App, key: &str, value: String) -> Task<super::Msg> {
    let mut request = match serde_json::from_str::<Value>(&app.http.editor.text()) {
        Ok(request) => request,
        Err(_) => {
            app.http.error =
                Some("The request could not be edited because its data is invalid.".into());
            return Task::none();
        }
    };
    if key == "method" && value == "WS" {
        request["kind"] = Value::String("websocket".to_owned());
        request["method"] = Value::String("GET".to_owned());
        app.http.request_kind = "websocket".to_owned();
        app.http.request_method = "GET".to_owned();
    } else if key == "method" && value == "GraphQL" {
        request["kind"] = Value::String("graphql".to_owned());
        request["method"] = Value::String("POST".to_owned());
        if request["body"]["type"] != "graphql" {
            request["body"] = json!({"type":"graphql","query":"","variables":""});
        }
        app.http.request_kind = "graphql".to_owned();
        app.http.request_method = "POST".to_owned();
    } else {
        request[key] = Value::String(value.clone());
        if key == "method" {
            request["kind"] = Value::String("http".to_owned());
            app.http.request_kind = "http".to_owned();
        }
    }
    app.http.editor = crate::app::http::Held::with_text(&request.to_string());
    app.http.request_is_dirty = true;
    if app.http.request_kind == "graphql" && app.http.request_tab == RequestSection::Body {
        super::http_editor::select_section(&mut app.http);
    }
    match key {
        "url" => {
            app.http.request_url = value;
            super::http_editor::sync_path_variables(&mut app.http);
            if app.http.request_tab == RequestSection::Params && !app.http.params_bulk_edit {
                super::http_editor::select_section(&mut app.http);
            }
        }
        "method" if value != "WS" && value != "GraphQL" => app.http.request_method = value,
        "name" => app.http.request_name = value,
        _ => {}
    }
    if key == "method" {
        app.http.menu = None;
    }
    app.http.error = None;
    persist_tabs(app)
}

pub(super) fn bulk_params(params: &[Value]) -> String {
    params
        .iter()
        .filter_map(|row| {
            let key = row.get("key").and_then(Value::as_str).unwrap_or("");
            let value = row.get("value").and_then(Value::as_str).unwrap_or("");
            if key.is_empty() {
                return None;
            }
            let prefix = if row.get("enabled").and_then(Value::as_bool) == Some(false) {
                "//"
            } else {
                ""
            };
            Some(format!("{prefix}{key}:{value}"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[path = "http_agents.rs"]
pub mod agents;
#[path = "http_body_file.rs"]
pub mod body_file;
#[path = "http_tabs.rs"]
mod http_tabs;
#[path = "http_results.rs"]
pub mod results;
use http_tabs::*;

/// Addresses a background answer to the project that asked for it.
pub(super) fn for_project(owner: Option<String>, message: HttpMsg) -> super::Msg {
    super::Msg::Http(HttpMsg::ForProject(owner, Box::new(message)))
}

fn switch_workspace(app: &mut super::App, folder: Option<String>) -> Task<super::Msg> {
    super::prefs::change_settings(app, |settings| settings.folder = folder);
    app.http.menu = None;
    load(app)
}

/// Whether the page or the side tab must read again: nothing is read yet, or another project was
/// chosen in the sidebar.
pub(super) fn follows_elsewhere(app: &super::App) -> bool {
    let panel = app.layout == super::Layout::Panel
        && app.settings.sessions.panel_open
        && app.settings.sessions.panel_tab == crate::sessions_prefs::SideTab::Http;
    if app.layout != super::Layout::Http && !panel {
        return false;
    }
    let unread = app.layout == super::Layout::Http
        && app.http.workspace.is_none()
        && !app.http.loading
        && app.http.error.is_none();
    unread || app.http.workspace.is_some() && app.http.owner != app.settings.folder
}

fn close_request(app: &mut super::App, id: &str) -> Task<super::Msg> {
    let socket = http_websocket::drop_socket(app, id);
    app.http.open_requests.retain(|request| request != id);
    app.http.diff.unpin(id);
    app.http.request_tabs.remove(id);
    if app.http.request_tab_id.as_deref() != Some(id) {
        return socket;
    }
    app.http.request_is_dirty = false;
    app.http.request_tab_id = None;
    if let Some(next) = app.http.open_requests.last().cloned() {
        super::http_editor::select_request(&mut app.http, &next);
    } else {
        app.http.request_id = None;
        app.http.request_tab_id = None;
        app.http.request_is_new = false;
        app.http.request_name.clear();
        app.http.request_url.clear();
        app.http.request_method.clear();
        app.http.response = None;
        app.http.editor = crate::app::http::Held::new();
    }
    socket
}

#[path = "http_session.rs"]
pub mod session;

#[path = "http_runs.rs"]
pub(crate) mod runs;

#[path = "http_run_records.rs"]
mod run_records;

#[path = "http_import.rs"]
mod import;
pub(crate) use import::is_curl;

#[path = "http_detached.rs"]
mod detached;

#[path = "http_disk.rs"]
pub mod disk;

#[path = "http_persistence.rs"]
mod http_persistence;
use http_persistence::*;

#[path = "http_collections.rs"]
mod http_collections;
use http_collections::*;

#[path = "http_file_picker.rs"]
mod http_file_picker;
pub use http_file_picker::confine_file;
#[path = "http_oauth.rs"]
mod http_oauth;

#[path = "http_update_body.rs"]
mod http_update_body;

#[path = "http_diff.rs"]
pub mod diff;
#[path = "http_edit_first.rs"]
mod edit_first;
#[path = "http_env.rs"]
pub mod env_page;
#[path = "http_folders.rs"]
pub mod folders;
#[path = "http_update_params.rs"]
mod http_update_params;
#[path = "http_matrix.rs"]
pub mod matrix;
#[path = "http_mocks.rs"]
pub mod mocks;
#[path = "http_parked.rs"]
mod parked;
#[path = "http_projects.rs"]
pub mod projects;
#[path = "http_quick.rs"]
pub mod quick;
#[path = "http_response_tools.rs"]
pub mod response_tools;
#[path = "http_tree_ops.rs"]
pub mod tree_ops;
#[path = "http_variables.rs"]
pub mod variables;
pub(super) use edit_first::edit_agent_request;
