//! HTTP workspace state and background actions for the native HTTP screen.

use dawsha_http::SecretProvider;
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
    /// Machine-local cookie jar rows loaded for the active project.
    pub cookies: Vec<Value>,
    /// Active WebSocket transport for the selected request.
    pub ws_session: Option<Arc<dawsha_http::WebSocketSession>>,
    /// WebSocket request connection id.
    pub ws_connection_id: Option<String>,
    /// Text currently entered in the WebSocket composer.
    pub ws_message: String,
    /// Timestamped WebSocket event log.
    pub ws_log: Vec<Value>,
    /// Whether the clear-all cookie confirmation is visible.
    pub confirm_clear_cookies: bool,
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
    /// Collection selected for a named delete confirmation.
    pub delete_collection: Option<(String, String)>,
    /// Environment selected for a named delete confirmation.
    pub delete_environment: Option<(String, String)>,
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
    Loaded(Result<(Value, Vec<Value>), String>),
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
    AskClearCookies,
    CancelClearCookies,
    ConfirmClearCookies,
    DeleteCookie(String, String, String),
    AskDeleteCollection,
    CancelDeleteCollection,
    ConfirmDeleteCollection,
    AskDeleteEnvironment(String),
    CancelDeleteEnvironment,
    ConfirmDeleteEnvironment,
    ConnectWebSocket,
    WebSocketConnected(Result<Arc<dawsha_http::WebSocketSession>, String>),
    WebSocketEvent(Value),
    DisconnectWebSocket,
    WebSocketMessage(String),
    SendWebSocketMessage,
}

/// Handles an HTTP screen action.
pub fn update(app: &mut super::App, message: HttpMsg) -> Task<super::Msg> {
    match message {
        HttpMsg::Load => load(app),
        HttpMsg::Loaded(result) => {
            app.http.loading = false;
            match result {
                Ok((workspace, cookies)) => {
                    app.http.collection_id = workspace
                        .get("collections")
                        .and_then(Value::as_array)
                        .and_then(|items| items.first())
                        .and_then(|item| item.get("id"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    app.http.workspace = Some(workspace);
                    app.http.cookies = cookies;
                    app.http.error = None;
                    super::http_editor::select_first_request(&mut app.http);
                }
                Err(error) => {
                    app.http.error = Some(error.clone());
                    app.http.ws_log.push(json!({
                        "connectionId": app.http.request_id.as_deref().unwrap_or("websocket"),
                        "kind":"error",
                        "at":now_millis(),
                        "text":error
                    }));
                }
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
        HttpMsg::AskClearCookies => {
            app.http.confirm_clear_cookies = true;
            Task::none()
        }
        HttpMsg::CancelClearCookies => {
            app.http.confirm_clear_cookies = false;
            Task::none()
        }
        HttpMsg::ConfirmClearCookies => {
            app.http.confirm_clear_cookies = false;
            update_cookies(app, None);
            Task::none()
        }
        HttpMsg::DeleteCookie(name, domain, path) => {
            update_cookies(app, Some((name, domain, path)));
            Task::none()
        }
        HttpMsg::AskDeleteCollection => {
            app.http.delete_collection = app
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
                .and_then(|item| {
                    Some((
                        item.get("id")?.as_str()?.to_owned(),
                        item.get("name")?.as_str()?.to_owned(),
                    ))
                });
            Task::none()
        }
        HttpMsg::CancelDeleteCollection => {
            app.http.delete_collection = None;
            Task::none()
        }
        HttpMsg::ConfirmDeleteCollection => {
            if let Some((id, _)) = app.http.delete_collection.take() {
                if let Some(workspace) = app.http.workspace.as_mut() {
                    if let Err(error) = dawsha_http::delete_collection(workspace, &id) {
                        app.http.error = Some(error);
                    } else {
                        app.http.collection_id = workspace["collections"]
                            .as_array()
                            .and_then(|items| items.first())
                            .and_then(|item| item["id"].as_str())
                            .map(str::to_owned);
                        app.http.request_id = None;
                    }
                }
                return save_workspace(app);
            }
            Task::none()
        }
        HttpMsg::AskDeleteEnvironment(id) => {
            app.http.delete_environment = app
                .http
                .workspace
                .as_ref()
                .and_then(|workspace| workspace.get("environments"))
                .and_then(Value::as_array)
                .and_then(|items| items.iter().find(|item| item["id"].as_str() == Some(&id)))
                .and_then(|item| Some((id, item["name"].as_str()?.to_owned())));
            Task::none()
        }
        HttpMsg::CancelDeleteEnvironment => {
            app.http.delete_environment = None;
            Task::none()
        }
        HttpMsg::ConfirmDeleteEnvironment => {
            if let Some((id, _)) = app.http.delete_environment.take() {
                if let Some(workspace) = app.http.workspace.as_mut() {
                    if let Err(error) = dawsha_http::delete_environment(workspace, &id) {
                        app.http.error = Some(error);
                    }
                }
                return save_workspace(app);
            }
            Task::none()
        }
        HttpMsg::ConnectWebSocket => connect_websocket(app),
        HttpMsg::WebSocketConnected(result) => {
            match result {
                Ok(session) => {
                    app.http.ws_connection_id = Some(session.id.clone());
                    app.http.ws_log.clear();
                    app.http.ws_log.push(json!({
                        "connectionId": session.id,
                        "kind":"open",
                        "at":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|value| value.as_millis()).unwrap_or_default(),
                        "text":"Connected"
                    }));
                    let events = dawsha_http::ws_events(session.clone());
                    app.http.ws_session = Some(session);
                    app.http.error = None;
                    return Task::run(events, |event| {
                        super::Msg::Http(HttpMsg::WebSocketEvent(event))
                    });
                }
                Err(error) => app.http.error = Some(error),
            }
            Task::none()
        }
        HttpMsg::WebSocketEvent(event) => {
            if app.http.ws_connection_id.as_deref()
                == event.get("connectionId").and_then(Value::as_str)
            {
                app.http.ws_log.push(event.clone());
                if app.http.ws_log.len() > 200 {
                    app.http.ws_log.remove(0);
                }
                if matches!(
                    event.get("kind").and_then(Value::as_str),
                    Some("close" | "error")
                ) {
                    app.http.ws_session = None;
                }
            }
            Task::none()
        }
        HttpMsg::DisconnectWebSocket => {
            if let Some(session) = app.http.ws_session.take() {
                let id = session.id.clone();
                return Task::perform(
                    async move { dawsha_http::ws_close(&session).await },
                    move |event| {
                        super::Msg::Http(HttpMsg::WebSocketEvent(event.unwrap_or_else(
                            |error| json!({"connectionId":id,"kind":"error","text":error}),
                        )))
                    },
                );
            }
            Task::none()
        }
        HttpMsg::WebSocketMessage(message) => {
            app.http.ws_message = message;
            Task::none()
        }
        HttpMsg::SendWebSocketMessage => {
            let Some(session) = app.http.ws_session.clone() else {
                return Task::none();
            };
            let message = std::mem::take(&mut app.http.ws_message);
            if message.is_empty() {
                return Task::none();
            }
            let id = session.id.clone();
            Task::perform(
                async move { dawsha_http::ws_send(&session, &message).await },
                move |event| {
                    super::Msg::Http(HttpMsg::WebSocketEvent(event.unwrap_or_else(
                        |error| json!({"connectionId":id,"kind":"error","text":error}),
                    )))
                },
            )
        }
    }
}

fn connect_websocket(app: &mut super::App) -> Task<super::Msg> {
    let Some(mut request) = super::http_editor::edited_request(&app.http).ok() else {
        app.http.error = Some("The WebSocket request is invalid.".to_owned());
        return Task::none();
    };
    let Some(workspace) = app.http.workspace.as_ref() else {
        return Task::none();
    };
    let collection = workspace
        .get("collections")
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == app.http.collection_id.as_deref()
            })
        });
    if request
        .get("auth")
        .and_then(|auth| auth.get("type"))
        .and_then(Value::as_str)
        == Some("inherit")
    {
        let folder = request
            .get("parentId")
            .and_then(Value::as_str)
            .and_then(|id| {
                collection
                    .and_then(|item| item.get("folders"))
                    .and_then(Value::as_object)
                    .and_then(|folders| folders.get(id))
            });
        request["auth"] = dawsha_http::resolve_auth(&request, folder, collection).clone();
    }
    let mut values = Vec::<(String, String)>::new();
    append_variables(&mut values, workspace.get("globals"));
    if let Some(collection) = collection {
        append_variables(&mut values, collection.get("variables"));
    }
    let environment = workspace
        .get("environments")
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str)
                    == workspace.get("activeEnvironmentId").and_then(Value::as_str)
            })
        });
    if let Some(environment) = environment {
        append_variables(&mut values, environment.get("variables"));
    }
    request = resolve_ws_value(request, &values);
    let Some(mut url) = request
        .get("url")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        app.http.error = Some("The WebSocket URL is missing.".to_owned());
        return Task::none();
    };
    let params = request
        .get("params")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    url = match dawsha_http::ws_url_with_params(&url, &params) {
        Ok(value) => value,
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    let mut headers = std::collections::BTreeMap::<String, String>::new();
    for header in request
        .get("headers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|header| header.get("enabled").and_then(Value::as_bool) != Some(false))
    {
        if let (Some(key), Some(value)) = (
            header.get("key").and_then(Value::as_str),
            header.get("value").and_then(Value::as_str),
        ) {
            headers.insert(key.to_ascii_lowercase(), value.to_owned());
        }
    }
    let mut auth = request
        .get("auth")
        .cloned()
        .unwrap_or_else(|| json!({"type":"none"}));
    if auth.get("type").and_then(Value::as_str) == Some("oauth2") {
        let Some(token_name) = auth.get("tokenVariable").and_then(Value::as_str) else {
            app.http.error = Some("The OAuth token variable is missing.".to_owned());
            return Task::none();
        };
        let environment_id = environment
            .and_then(|item| item.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("globals");
        let (_, _, secret_path) = paths(app);
        let store = crate::secrets::WindowsSecretStore::new(secret_path);
        let token = store
            .get(environment_id, token_name)
            .ok()
            .flatten()
            .or_else(|| store.get("globals", token_name).ok().flatten());
        let Some(token) = token else {
            app.http.error =
                Some("Fetch the OAuth access token before connecting the WebSocket.".to_owned());
            return Task::none();
        };
        auth = json!({"type":"bearer","token":token});
    }
    if let Err(error) = dawsha_http::apply_auth(&auth, &mut url, &mut headers) {
        app.http.error = Some(error);
        return Task::none();
    }
    if request
        .get("settings")
        .and_then(|settings| settings.get("useCookieJar"))
        .and_then(Value::as_bool)
        != Some(false)
        && !headers.contains_key("cookie")
    {
        let jar = app
            .http
            .cookies
            .iter()
            .filter_map(cookie_from_value)
            .collect::<Vec<_>>();
        let cookie_url = url
            .replacen("ws://", "http://", 1)
            .replacen("wss://", "https://", 1);
        let cookie = dawsha_http::cookies_for(&cookie_url, &jar, now_millis());
        if !cookie.is_empty() {
            headers.insert("cookie".into(), cookie);
        }
    }
    let headers = headers.into_iter().collect::<Vec<_>>();
    let mut secrets = values
        .iter()
        .map(|(_, value)| value.clone())
        .collect::<Vec<_>>();
    secrets.extend(app.http.cookies.iter().filter_map(|cookie| {
        cookie
            .get("value")
            .and_then(Value::as_str)
            .map(str::to_owned)
    }));
    for key in [
        "token",
        "password",
        "clientSecret",
        "secretKey",
        "sessionToken",
    ] {
        if let Some(value) = request
            .get("auth")
            .and_then(|auth| auth.get(key))
            .and_then(Value::as_str)
        {
            secrets.push(value.to_owned());
        }
    }
    if let Some(token) = auth.get("token").and_then(Value::as_str) {
        secrets.push(token.to_owned());
    }
    let id = request
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("websocket")
        .to_owned();
    Task::perform(
        async move {
            let (session, _opened) =
                dawsha_http::ws_connect_with_headers(&url, id, &headers, &secrets).await?;
            Ok::<_, String>(Arc::new(session))
        },
        |result| match result {
            Ok(session) => super::Msg::Http(HttpMsg::WebSocketConnected(Ok(session))),
            Err(error) => super::Msg::Http(HttpMsg::WebSocketConnected(Err(error))),
        },
    )
}

fn append_variables(values: &mut Vec<(String, String)>, variables: Option<&Value>) {
    for variable in variables.and_then(Value::as_array).into_iter().flatten() {
        if variable.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let Some(key) = variable.get("key").and_then(Value::as_str) else {
            continue;
        };
        let value = variable
            .get("currentValue")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .or_else(|| variable.get("sharedValue").and_then(Value::as_str))
            .or_else(|| variable.get("value").and_then(Value::as_str))
            .unwrap_or("");
        values.retain(|(existing, _)| existing != key);
        values.push((key.to_owned(), value.to_owned()));
    }
}

fn resolve_ws_value(value: Value, values: &[(String, String)]) -> Value {
    match value {
        Value::String(text) => {
            let refs = values
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect::<Vec<_>>();
            Value::String(dawsha_http::replace_variables(&text, &refs))
        }
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|item| resolve_ws_value(item, values))
                .collect(),
        ),
        Value::Object(items) => Value::Object(
            items
                .into_iter()
                .map(|(key, item)| (key, resolve_ws_value(item, values)))
                .collect(),
        ),
        other => other,
    }
}

fn cookie_from_value(value: &Value) -> Option<dawsha_http::Cookie> {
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
            // Taken before the read: a change made meanwhile then refuses the next save instead of being missed.
            guard.remember(&root);
            let workspace =
                dawsha_http::load_workspace_with_secrets(&root, &machine, &store, &store)?;
            let machine_state = dawsha_http::load_machine_state(&machine, &store)?;
            let cookies = machine_state
                .get("cookies")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            Ok((workspace, cookies))
        },
        |result| super::Msg::Http(HttpMsg::Loaded(result)),
    )
}

fn update_cookies(app: &mut super::App, remove: Option<(String, String, String)>) {
    let (_, machine, secrets) = paths(app);
    let mut state = match dawsha_http::load_machine_state(
        &machine,
        &crate::secrets::WindowsSecretStore::new(secrets.clone()),
    ) {
        Ok(state) => state,
        Err(error) => {
            app.http.error = Some(error);
            return;
        }
    };
    let mut cookies = state
        .get("cookies")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some((name, domain, path)) = remove {
        cookies.retain(|cookie| {
            cookie["name"].as_str() != Some(&name)
                || cookie["domain"].as_str() != Some(&domain)
                || cookie["path"].as_str() != Some(&path)
        });
    } else {
        cookies.clear();
    }
    state["cookies"] = Value::Array(cookies.clone());
    let store = crate::secrets::WindowsSecretStore::new(secrets);
    if let Err(error) = dawsha_http::save_machine_state(&machine, &state, &store) {
        app.http.error = Some(error);
    } else {
        app.http.cookies = cookies;
        app.http.error = None;
    }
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
