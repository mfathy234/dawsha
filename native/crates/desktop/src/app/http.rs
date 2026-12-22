//! HTTP workspace state and background actions for the native HTTP screen.

use iced::widget::text_editor;
use iced::Task;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// State shown by the HTTP workspace.
#[derive(Default)]
pub struct HttpState {
    /// Electron-compatible workspace data.
    pub workspace: Option<Value>,
    /// Workspace loading has started.
    pub loading: bool,
    /// Workspace load or save error.
    pub error: Option<String>,
    /// Selected collection id.
    pub collection_id: Option<String>,
    /// Selected request id.
    pub request_id: Option<String>,
    /// JSON editor for the selected request, including all supported auth and body kinds.
    pub editor: text_editor::Content,
    /// JavaScript editor for the selected request's active script phase.
    pub script_editor: text_editor::Content,
    /// Whether the active script editor shows the pre-request or post-response phase.
    pub script_phase: bool,
    /// Last request result.
    pub response: Option<Value>,
    /// Request is currently running.
    pub sending: bool,
    /// Cancels the active request.
    pub send_cancel: Option<Arc<AtomicBool>>,
    /// Collection runner is currently running.
    pub running: bool,
    /// Cancels the collection runner.
    pub run_cancel: Option<Arc<AtomicBool>>,
    /// Latest collection run progress.
    pub progress: Option<dawsha_http::RunProgress>,
    /// The item awaiting delete confirmation: request id and its preview.
    pub delete_request: Option<(String, Vec<String>)>,
    /// Destination folder id for Move, empty means the collection root.
    pub move_parent: String,
    /// Active per-collection loopback server.
    pub mock_server: Option<dawsha_http::MockServer>,
    /// Manager that owns the active mock listener.
    pub mock_manager: Option<Arc<dawsha_http::MockServers>>,
    /// The workspace files as last read or written.
    pub disk: crate::files_load::WorkspaceGuard,
}

/// Actions available on the HTTP screen.
#[derive(Debug, Clone)]
pub enum HttpMsg {
    Load,
    Loaded(Result<Value, String>),
    SelectCollection(String),
    SelectRequest(String),
    Edit(text_editor::Action),
    ScriptEdit(text_editor::Action),
    ScriptPhase(bool),
    Save,
    Saved(Result<(), String>),
    AddCollection,
    AddRequest,
    DuplicateCollection,
    MoveRequest,
    MoveParent(String),
    AskDeleteRequest,
    CancelDelete,
    ConfirmDelete,
    SetEnvironment(Option<String>),
    Send,
    Sent(Result<Value, String>),
    CancelSend,
    RunCollection,
    RunProgress(dawsha_http::RunProgress),
    RunFinished(Result<Vec<dawsha_http::RunStep>, String>),
    CancelRun,
    StartMock,
    StopMock,
}

/// Handles an HTTP screen action.
pub fn update(app: &mut super::App, message: HttpMsg) -> Task<super::Msg> {
    match message {
        HttpMsg::Load => load(app),
        HttpMsg::Loaded(result) => {
            app.http.loading = false;
            match result {
                Ok(workspace) => {
                    app.http.collection_id = workspace
                        .get("collections")
                        .and_then(Value::as_array)
                        .and_then(|items| items.first())
                        .and_then(|item| item.get("id"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    app.http.workspace = Some(workspace);
                    app.http.error = None;
                    super::http_editor::select_first_request(&mut app.http);
                }
                Err(error) => app.http.error = Some(error),
            }
            Task::none()
        }
        HttpMsg::SelectCollection(id) => {
            app.http.collection_id = Some(id);
            app.http.request_id = None;
            super::http_editor::select_first_request(&mut app.http);
            Task::none()
        }
        HttpMsg::SelectRequest(id) => {
            super::http_editor::select_request(&mut app.http, &id);
            Task::none()
        }
        HttpMsg::Edit(action) => {
            app.http.editor.perform(action);
            Task::none()
        }
        HttpMsg::ScriptEdit(action) => {
            app.http.script_editor.perform(action);
            Task::none()
        }
        HttpMsg::ScriptPhase(pre) => {
            if let Ok(mut edited) = super::http_editor::edited_request(&app.http) {
                let previous = if app.http.script_phase {
                    "preRequest"
                } else {
                    "postResponse"
                };
                edited["scripts"][previous] = Value::String(app.http.script_editor.text());
                app.http.editor = text_editor::Content::with_text(&edited.to_string());
            }
            app.http.script_phase = pre;
            super::http_editor::select_script(&mut app.http);
            Task::none()
        }
        HttpMsg::Save => save(app),
        HttpMsg::Saved(result) => {
            if let Err(error) = result {
                app.http.error = Some(error);
            } else {
                app.http.error = None;
            }
            Task::none()
        }
        HttpMsg::AddCollection => add_collection(app),
        HttpMsg::AddRequest => add_request(app),
        HttpMsg::DuplicateCollection => duplicate_collection(app),
        HttpMsg::MoveRequest => move_request(app),
        HttpMsg::MoveParent(value) => {
            app.http.move_parent = value;
            Task::none()
        }
        HttpMsg::AskDeleteRequest => {
            let Some((workspace, collection_id, request_id)) =
                super::http_editor::selected(&app.http)
            else {
                return Task::none();
            };
            app.http.delete_request =
                dawsha_http::delete_request_preview(workspace, collection_id, request_id)
                    .ok()
                    .map(|preview| (request_id.to_owned(), preview));
            Task::none()
        }
        HttpMsg::CancelDelete => {
            app.http.delete_request = None;
            Task::none()
        }
        HttpMsg::ConfirmDelete => delete_request(app),
        HttpMsg::SetEnvironment(id) => {
            if let Some(workspace) = app.http.workspace.as_mut() {
                workspace["activeEnvironmentId"] = id.map_or(Value::Null, Value::String);
                return save(app);
            }
            Task::none()
        }
        HttpMsg::Send => super::http_run::send(app),
        HttpMsg::Sent(result) => {
            app.http.sending = false;
            app.http.send_cancel = None;
            match result {
                Ok(response) => app.http.response = Some(response),
                Err(error) => app.http.response = Some(json!({"error": error})),
            }
            Task::none()
        }
        HttpMsg::CancelSend => {
            if let Some(cancel) = &app.http.send_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            Task::none()
        }
        HttpMsg::RunCollection => super::http_run::run_collection(app),
        HttpMsg::RunProgress(progress) => {
            app.http.progress = Some(progress);
            Task::none()
        }
        HttpMsg::RunFinished(result) => {
            app.http.running = false;
            app.http.run_cancel = None;
            match result {
                Ok(steps) => {
                    if let Some(progress) = app.http.progress.as_mut() {
                        progress.steps = steps;
                        progress.done = true;
                    }
                }
                Err(error) => app.http.error = Some(error),
            }
            Task::none()
        }
        HttpMsg::CancelRun => {
            if let Some(cancel) = &app.http.run_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            Task::none()
        }
        HttpMsg::StartMock => start_mock(app),
        HttpMsg::StopMock => {
            if let (Some(manager), Some(server)) = (&app.http.mock_manager, &app.http.mock_server) {
                let _ = manager.stop(&server.id);
            }
            app.http.mock_server = None;
            app.http.mock_manager = None;
            Task::none()
        }
    }
}

fn start_mock(app: &mut super::App) -> Task<super::Msg> {
    let Some(collection) = app
        .http
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == app.http.collection_id.as_deref()
            })
        })
        .cloned()
    else {
        return Task::none();
    };
    let id = format!("http-{}", std::process::id());
    let collection_id = collection
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("collection")
        .to_owned();
    let loader_collection_id = collection_id.clone();
    let manager = Arc::new(dawsha_http::MockServers::new(
        move |requested| {
            if requested == loader_collection_id {
                Ok(collection.clone())
            } else {
                Err("The selected collection is unavailable.".into())
            }
        },
        |_, _| {},
    ));
    let mock = dawsha_http::MockServer {
        id: id.clone(),
        name: "Current collection mock".to_owned(),
        collection_id,
        port: 0,
        delay_ms: 0,
        running: false,
    };
    match manager.start(mock) {
        Ok(started) => {
            app.http.mock_server = Some(started);
            app.http.mock_manager = Some(manager);
            app.http.error = None;
        }
        Err(error) => app.http.error = Some(error),
    }
    Task::none()
}

fn paths(app: &super::App) -> (PathBuf, PathBuf, PathBuf) {
    let root = dawsha_http::workspace_root(app.settings.folder.as_deref());
    let data = dawsha_supervisor::paths::data_dir();
    (root, data.join("http-machine.json"), data.join("secrets"))
}

fn load(app: &mut super::App) -> Task<super::Msg> {
    if app.http.loading {
        return Task::none();
    }
    app.http.loading = true;
    app.http.error = None;
    let (root, machine, secrets) = paths(app);
    let guard = app.http.disk.clone();
    Task::perform(
        async move {
            let store = crate::secrets::WindowsSecretStore::new(secrets);
            let loaded = dawsha_http::load_workspace_with_secrets(&root, &machine, &store, &store);
            guard.remember(&root);
            loaded
        },
        |result| super::Msg::Http(HttpMsg::Loaded(result)),
    )
}

fn save(app: &mut super::App) -> Task<super::Msg> {
    let Some((workspace, collection_id, request_id)) = super::http_editor::selected(&app.http)
    else {
        return Task::none();
    };
    let mut request = match super::http_editor::edited_request(&app.http) {
        Ok(request) => request,
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    let script_key = if app.http.script_phase {
        "preRequest"
    } else {
        "postResponse"
    };
    request["scripts"][script_key] = Value::String(app.http.script_editor.text());
    request["id"] = Value::String(request_id.to_owned());
    let mut workspace = workspace.clone();
    let Some(collection) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(collection_id))
        })
    else {
        app.http.error = Some("The selected collection was not found.".to_owned());
        return Task::none();
    };
    if let Err(error) = dawsha_http::save_request(collection, None, request) {
        app.http.error = Some(error);
        return Task::none();
    }
    app.http.workspace = Some(workspace);
    save_workspace(app)
}

fn save_workspace(app: &mut super::App) -> Task<super::Msg> {
    let Some(workspace) = app.http.workspace.clone() else {
        return Task::none();
    };
    let (root, machine, secrets) = paths(app);
    let guard = app.http.disk.clone();
    Task::perform(
        async move {
            let store = crate::secrets::WindowsSecretStore::new(secrets);
            guard.save(&root, || {
                dawsha_http::save_workspace_with_secrets(
                    &root, &workspace, &machine, &store, &store,
                )
            })
        },
        |result| super::Msg::Http(HttpMsg::Saved(result)),
    )
}

fn fresh_id(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        crate::services_ui::now_millis()
    )
}

fn add_collection(app: &mut super::App) -> Task<super::Msg> {
    let Some(workspace) = app.http.workspace.as_mut() else {
        return Task::none();
    };
    let id = fresh_id("collection");
    let collection = json!({"id":id,"name":"New collection","auth":{"type":"inherit"},"variables":[],"order":[],"folders":{},"requests":{}});
    if let Some(items) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
    {
        items.push(collection);
        app.http.collection_id = Some(id);
        app.http.request_id = None;
        app.http.editor = text_editor::Content::new();
        app.http.script_editor = text_editor::Content::new();
    }
    save_workspace(app)
}

fn add_request(app: &mut super::App) -> Task<super::Msg> {
    let Some(workspace) = app.http.workspace.as_mut() else {
        return Task::none();
    };
    let Some(collection) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items.iter_mut().find(|item| {
                item.get("id").and_then(Value::as_str) == app.http.collection_id.as_deref()
            })
        })
    else {
        return Task::none();
    };
    let id = fresh_id("request");
    let request = json!({"id":id,"name":"New request","method":"GET","url":"https://","params":[],"headers":[],"auth":{"type":"inherit"},"body":{"type":"none","raw":""},"settings":{}});
    if let Err(error) = dawsha_http::save_request(collection, None, request.clone()) {
        app.http.error = Some(error);
        return Task::none();
    }
    app.http.request_id = Some(id);
    app.http.editor = text_editor::Content::with_text(&request.to_string());
    app.http.script_editor = text_editor::Content::new();
    save_workspace(app)
}

fn duplicate_collection(app: &mut super::App) -> Task<super::Msg> {
    let (Some(workspace), Some(id)) = (app.http.workspace.as_mut(), app.http.collection_id.clone())
    else {
        return Task::none();
    };
    let copy = fresh_id("collection");
    let name = format!(
        "{} copy",
        workspace
            .get("collections")
            .and_then(Value::as_array)
            .and_then(|items| items
                .iter()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(&id)))
            .and_then(|item| item.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("Collection")
    );
    if let Err(error) = dawsha_http::duplicate_collection(workspace, &id, &copy, &name) {
        app.http.error = Some(error);
    } else {
        app.http.collection_id = Some(copy);
        super::http_editor::select_first_request(&mut app.http);
    }
    save_workspace(app)
}

fn move_request(app: &mut super::App) -> Task<super::Msg> {
    let (Some(workspace), Some(collection_id), Some(request_id)) = (
        app.http.workspace.as_mut(),
        app.http.collection_id.clone(),
        app.http.request_id.clone(),
    ) else {
        return Task::none();
    };
    let Some(collection) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(&collection_id))
        })
    else {
        return Task::none();
    };
    let parent = if app.http.move_parent.trim().is_empty() {
        None
    } else {
        Some(app.http.move_parent.trim())
    };
    if let Err(error) = dawsha_http::move_item(collection, &request_id, parent, 0) {
        app.http.error = Some(error);
    }
    save_workspace(app)
}

fn delete_request(app: &mut super::App) -> Task<super::Msg> {
    let Some((request_id, _)) = app.http.delete_request.take() else {
        return Task::none();
    };
    let (Some(workspace), Some(collection_id)) =
        (app.http.workspace.as_mut(), app.http.collection_id.clone())
    else {
        return Task::none();
    };
    let Some(collection) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(&collection_id))
        })
    else {
        return Task::none();
    };
    if let Err(error) = dawsha_http::delete_request(collection, &request_id) {
        app.http.error = Some(error);
    }
    super::http_editor::select_first_request(&mut app.http);
    save_workspace(app)
}
