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
    /// The active HTTP workspace section.
    pub page: HttpPage,
    /// Collection request search text.
    pub search: String,
    /// Completed requests kept in this window for the History view.
    pub history: Vec<Value>,
    /// Search text for visible history entries.
    pub history_search: String,
    /// Selected history entry index in the filtered list.
    pub history_selected: Option<usize>,
    /// Request row whose action menu is open.
    pub request_menu: Option<String>,
    /// Whether the workspace folder picker is expanded.
    pub workspace_picker_open: bool,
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
    /// Whether the editor currently holds a request that has not been saved.
    pub request_is_new: bool,
    /// Open saved request tabs in the active collection.
    pub open_requests: Vec<String>,
    /// Editable request name shown in the request header.
    pub request_name: String,
    /// Editable request URL shown in the request line.
    pub request_url: String,
    /// Editable HTTP method shown in the request line.
    pub request_method: String,
    /// Request type for the selected request.
    pub request_kind: String,
    /// Whether the HTTP method menu is expanded.
    pub method_menu_open: bool,
    /// Whether the environment quick look is visible.
    pub quick_look_open: bool,
    /// Whether the HTTP console is open.
    pub console_open: bool,
    /// Whether the HTTP shortcuts list is visible.
    pub shortcuts_open: bool,
    /// Whether the generated request code drawer is visible.
    pub code_open: bool,
    /// Language shown in the request code drawer.
    pub code_language: String,
    /// Request and response arrangement.
    pub layout: HttpLayout,
    /// Active request editor section.
    pub request_tab: RequestSection,
    /// JSON editor for the active request section.
    pub section_editor: text_editor::Content,
    /// Enabled request headers shown on the Headers tab.
    pub header_count: usize,
    /// Active response detail section.
    pub response_tab: ResponseSection,
    /// Whether response JSON is shown raw.
    pub response_raw: bool,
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
    /// Iterations configured for the collection runner; none means one.
    pub runner_iterations: Option<usize>,
    /// Delay between collection requests in milliseconds.
    pub runner_delay_ms: u64,
    /// Whether the collection runner stops after the first failure.
    pub runner_stop_on_failure: bool,
    /// Request ids excluded from the collection runner.
    pub runner_skipped: Vec<String>,
    /// Explicit request order for the collection runner.
    pub runner_order: Vec<String>,
    /// Optional workspace-confined runner data file.
    pub runner_data_file: Option<String>,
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

/// Request and response arrangement in the HTTP workspace.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HttpLayout {
    /// Request and response appear side by side.
    #[default]
    Side,
    /// Request and response appear stacked.
    Stack,
    /// Legacy stored code mode, now shown as a request code drawer.
    Code,
}

/// Request editor section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RequestSection {
    /// Query and path parameters.
    #[default]
    Params,
    /// Request authorization.
    Authorization,
    /// Request headers.
    Headers,
    /// Request body.
    Body,
    /// Pre-request and post-response scripts.
    Scripts,
    /// Request settings.
    Settings,
    /// Earlier calls for this request.
    History,
}

/// Response detail section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ResponseSection {
    /// Response body.
    #[default]
    Body,
    /// Response headers.
    Headers,
    /// Script test results.
    Tests,
    /// Response timing.
    Timing,
    /// Request sent to the server.
    Request,
}

/// Workspace data, cookie history, saved HTTP history, layout and code drawer state.
pub type HttpWorkspaceLoad = (Value, Vec<Value>, Vec<Value>, HttpLayout, bool);

/// A section in the HTTP workspace navigation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HttpPage {
    /// Request collections and the active request.
    #[default]
    Collections,
    /// Environment values and active environment selection.
    Environments,
    /// Completed requests from this window.
    History,
    /// Collection runner controls and latest progress.
    Runner,
    /// Mock listener and its latest calls.
    Mocks,
}

/// Actions available on the HTTP screen.
#[derive(Debug, Clone)]
pub enum HttpMsg {
    /// Changes the visible HTTP workspace section.
    Navigate(HttpPage),
    /// Updates the request tree filter.
    Search(String),
    /// Updates the history filter.
    HistorySearch(String),
    /// Selects a visible history entry.
    SelectHistory(usize),
    /// Opens or closes a request row action menu.
    ToggleRequestMenu(Option<String>),
    /// Duplicates a request from its collection row menu.
    DuplicateRequest(String),
    /// Opens delete confirmation for a request row.
    AskDeleteRequestId(String),
    /// Opens the workspace-confined cURL import picker.
    ImportCurlFile,
    /// Imported cURL request ready to add to the workspace.
    ImportedCurl(Result<Option<Value>, String>),
    /// History persistence completed on the worker thread.
    HistorySaved(Result<(), String>),
    /// Layout persistence completed on the worker thread.
    LayoutSaved(Result<(), String>),
    /// Opens or closes the workspace picker in the side column footer.
    ToggleWorkspacePicker,
    /// Changes the active HTTP workspace folder.
    SwitchWorkspace(Option<String>),
    /// Loads a saved request into the request tabs.
    Load,
    /// Workspace, cookies and history finished loading.
    Loaded(Result<HttpWorkspaceLoad, String>),
    /// Selects a collection in the side tree.
    SelectCollection(String),
    /// Selects a request in the side tree.
    SelectRequest(String),
    /// Activates a request tab.
    ActivateRequest(String),
    /// Closes a request tab.
    CloseRequest(String),
    /// Updates the request URL.
    SetRequestUrl(String),
    /// Updates the request name.
    SetRequestName(String),
    /// Updates the request method or kind.
    SetRequestMethod(String),
    /// Expands or closes the request method picker.
    ToggleMethodMenu,
    /// Chooses a request and response arrangement.
    SetLayout(HttpLayout),
    /// Shows or hides the environment quick look.
    ToggleQuickLook,
    /// Shows or hides the HTTP console.
    ToggleConsole,
    /// Shows or hides the HTTP shortcuts list.
    ToggleShortcuts,
    /// Shows or hides the generated request code drawer.
    ToggleCode,
    /// Changes the generated request code language.
    SetCodeLanguage(String),
    /// Selects a request editor section.
    SetRequestSection(RequestSection),
    /// Applies an edit to the request section JSON.
    SectionEdit(text_editor::Action),
    /// Selects a response detail section.
    SetResponseSection(ResponseSection),
    /// Switches between pretty and raw response body text.
    ToggleResponseRaw,
    /// Applies a JSON editor action to the request.
    Edit(text_editor::Action),
    /// Applies an editor action to the request script.
    ScriptEdit(text_editor::Action),
    /// Selects the pre-request or post-response script.
    ScriptPhase(bool),
    /// Saves the edited request.
    Save,
    /// Request save completed.
    Saved(Result<(), String>),
    /// Adds a collection.
    AddCollection,
    /// Adds a request.
    AddRequest,
    /// Duplicates the selected collection.
    DuplicateCollection,
    /// Moves the selected request to the chosen folder.
    MoveRequest,
    /// Chooses a destination folder for the move dialog.
    MoveParent(String),
    /// Opens delete confirmation for the selected request.
    AskDeleteRequest,
    /// Closes the request delete confirmation.
    CancelDelete,
    /// Deletes the selected request after confirmation.
    ConfirmDelete,
    /// Changes the active environment.
    SetEnvironment(Option<String>),
    /// Sends the edited HTTP request.
    Send,
    /// HTTP request completed.
    Sent(Result<Value, String>),
    /// Cancels the active HTTP request.
    CancelSend,
    /// Starts a collection run.
    RunCollection,
    /// Updates collection run progress.
    RunProgress(dawsha_http::RunProgress),
    /// Collection run completed.
    RunFinished(Result<Vec<dawsha_http::RunStep>, String>),
    /// Cancels the active collection run.
    CancelRun,
    /// Updates collection runner iterations.
    RunnerIterations(String),
    /// Updates delay between runner requests.
    RunnerDelay(String),
    /// Changes whether a runner stops after a failure.
    RunnerStopOnFailure(bool),
    /// Includes or excludes a request in the runner.
    RunnerToggleRequest(String),
    /// Moves a request in the runner order.
    RunnerMoveRequest(String, bool),
    /// Opens the runner data file picker.
    PickRunnerData,
    /// Runner data file selection completed.
    RunnerDataPicked(Result<Option<String>, String>),
    /// Starts the selected collection mock server.
    StartMock,
    /// Stops the active mock server.
    StopMock,
    /// Opens cookie clearing confirmation.
    AskClearCookies,
    /// Closes cookie clearing confirmation.
    CancelClearCookies,
    /// Clears saved cookies after confirmation.
    ConfirmClearCookies,
    /// Deletes one saved cookie by its identifying fields.
    DeleteCookie(String, String, String),
    /// Opens collection deletion confirmation.
    AskDeleteCollection,
    /// Closes collection deletion confirmation.
    CancelDeleteCollection,
    /// Deletes a collection after confirmation.
    ConfirmDeleteCollection,
    /// Opens environment deletion confirmation.
    AskDeleteEnvironment(String),
    /// Closes environment deletion confirmation.
    CancelDeleteEnvironment,
    /// Deletes an environment after confirmation.
    ConfirmDeleteEnvironment,
    /// Opens the WebSocket connection.
    ConnectWebSocket,
    /// WebSocket connection attempt completed.
    WebSocketConnected(Result<Arc<dawsha_http::WebSocketSession>, String>),
    /// Appends one WebSocket event to the visible log.
    WebSocketEvent(Value),
    /// Closes the WebSocket connection.
    DisconnectWebSocket,
    /// Updates the WebSocket message composer.
    WebSocketMessage(String),
    /// Sends the composed WebSocket message.
    SendWebSocketMessage,
}

/// Handles an HTTP screen action.
pub fn update(app: &mut super::App, message: HttpMsg) -> Task<super::Msg> {
    match message {
        HttpMsg::Navigate(page) => {
            app.http.page = page;
            Task::none()
        }
        HttpMsg::Search(value) => {
            app.http.search = value;
            Task::none()
        }
        HttpMsg::HistorySearch(value) => {
            app.http.history_search = value;
            app.http.history_selected = None;
            Task::none()
        }
        HttpMsg::SelectHistory(index) => {
            app.http.history_selected = Some(index);
            Task::none()
        }
        HttpMsg::ToggleRequestMenu(id) => {
            app.http.request_menu = id;
            Task::none()
        }
        HttpMsg::DuplicateRequest(id) => duplicate_request(app, &id),
        HttpMsg::AskDeleteRequestId(id) => {
            app.http.request_id = Some(id);
            app.http.request_menu = None;
            update(app, HttpMsg::AskDeleteRequest)
        }
        HttpMsg::ImportCurlFile => import_curl_file(app),
        HttpMsg::ImportedCurl(result) => import_curl_result(app, result),
        HttpMsg::HistorySaved(result) => {
            if let Err(error) = result {
                app.http.error = Some(error);
            }
            Task::none()
        }
        HttpMsg::LayoutSaved(result) => {
            if let Err(error) = result {
                app.http.error = Some(error);
            }
            Task::none()
        }
        HttpMsg::ToggleWorkspacePicker => {
            app.http.workspace_picker_open = !app.http.workspace_picker_open;
            Task::none()
        }
        HttpMsg::SwitchWorkspace(folder) => {
            if app.http.request_is_new {
                app.http.error =
                    Some("Save the new request before switching workspaces.".to_owned());
                return Task::none();
            }
            super::prefs::change_settings(app, |settings| settings.folder = folder);
            app.http.workspace = None;
            app.http.collection_id = None;
            app.http.request_id = None;
            app.http.workspace_picker_open = false;
            load(app)
        }
        HttpMsg::ActivateRequest(id) => {
            if app.http.request_is_new {
                app.http.error =
                    Some("Save the new request before opening another request.".to_owned());
                return Task::none();
            }
            if app.http.workspace.as_ref().is_some_and(|workspace| {
                workspace
                    .get("collections")
                    .and_then(Value::as_array)
                    .is_some_and(|collections| {
                        collections.iter().any(|collection| {
                            collection.get("id").and_then(Value::as_str)
                                == app.http.collection_id.as_deref()
                                && collection
                                    .get("requests")
                                    .and_then(|requests| requests.get(&id))
                                    .is_some()
                        })
                    })
            }) {
                super::http_editor::select_request(&mut app.http, &id);
            }
            Task::none()
        }
        HttpMsg::CloseRequest(id) => {
            app.http.open_requests.retain(|request| request != &id);
            if app.http.request_id.as_deref() == Some(&id) {
                if let Some(next) = app.http.open_requests.last().cloned() {
                    super::http_editor::select_request(&mut app.http, &next);
                } else {
                    app.http.request_id = None;
                    app.http.request_name.clear();
                    app.http.request_url.clear();
                    app.http.request_method.clear();
                    app.http.editor = text_editor::Content::new();
                }
            }
            Task::none()
        }
        HttpMsg::SetRequestUrl(value) => update_request_field(app, "url", value),
        HttpMsg::SetRequestName(value) => update_request_field(app, "name", value),
        HttpMsg::SetRequestMethod(value) => update_request_field(app, "method", value),
        HttpMsg::ToggleMethodMenu => {
            app.http.method_menu_open = !app.http.method_menu_open;
            Task::none()
        }
        HttpMsg::SetLayout(layout) => {
            if layout == HttpLayout::Code {
                app.http.code_open = !app.http.code_open;
            } else {
                app.http.layout = layout;
            }
            persist_layout(app)
        }
        HttpMsg::ToggleQuickLook => {
            app.http.quick_look_open = !app.http.quick_look_open;
            Task::none()
        }
        HttpMsg::ToggleConsole => {
            app.http.console_open = !app.http.console_open;
            Task::none()
        }
        HttpMsg::ToggleShortcuts => {
            app.http.shortcuts_open = !app.http.shortcuts_open;
            Task::none()
        }
        HttpMsg::ToggleCode => {
            app.http.code_open = !app.http.code_open;
            persist_layout(app)
        }
        HttpMsg::SetCodeLanguage(language) => {
            if ["curl", "fetch", "csharp", "python", "http"].contains(&language.as_str()) {
                app.http.code_language = language;
            }
            Task::none()
        }
        HttpMsg::SetRequestSection(section) => {
            match super::http_editor::edited_request(&app.http) {
                Ok(request) => {
                    app.http.editor = text_editor::Content::with_text(&request.to_string())
                }
                Err(error) => {
                    app.http.error = Some(error);
                    return Task::none();
                }
            }
            app.http.request_tab = section;
            super::http_editor::select_section(&mut app.http);
            Task::none()
        }
        HttpMsg::SectionEdit(action) => {
            app.http.section_editor.perform(action);
            if app.http.request_tab == RequestSection::Headers {
                app.http.header_count =
                    serde_json::from_str::<Value>(&app.http.section_editor.text())
                        .ok()
                        .and_then(|value| value.as_array().map(Vec::len))
                        .unwrap_or_default();
            }
            Task::none()
        }
        HttpMsg::SetResponseSection(section) => {
            app.http.response_tab = section;
            Task::none()
        }
        HttpMsg::ToggleResponseRaw => {
            app.http.response_raw = !app.http.response_raw;
            Task::none()
        }
        HttpMsg::Load => load(app),
        HttpMsg::Loaded(result) => {
            app.http.loading = false;
            match result {
                Ok((workspace, cookies, history, layout, code_open)) => {
                    app.http.layout = layout;
                    app.http.code_open = code_open;
                    app.http.collection_id = workspace
                        .get("collections")
                        .and_then(Value::as_array)
                        .and_then(|items| items.first())
                        .and_then(|item| item.get("id"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    let mut workspace = workspace;
                    if workspace
                        .get("collections")
                        .and_then(Value::as_array)
                        .is_none_or(Vec::is_empty)
                    {
                        let id = fresh_id("collection");
                        if let Some(collections) = workspace
                            .get_mut("collections")
                            .and_then(Value::as_array_mut)
                        {
                            collections.push(json!({"id":id,"name":"New collection","auth":{"type":"inherit"},"variables":[],"order":[],"folders":{},"requests":{}}));
                        }
                        app.http.collection_id = Some(id);
                    }
                    app.http.workspace = Some(workspace);
                    app.http.cookies = cookies;
                    app.http.history = history;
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
            if app.http.request_is_new {
                app.http.error =
                    Some("Save the new request before changing collections.".to_owned());
                return Task::none();
            }
            app.http.collection_id = Some(id);
            app.http.request_id = None;
            super::http_editor::select_first_request(&mut app.http);
            Task::none()
        }
        HttpMsg::SelectRequest(id) => {
            if app.http.request_is_new {
                app.http.error =
                    Some("Save the new request before opening another request.".to_owned());
                return Task::none();
            }
            if !app.http.open_requests.iter().any(|open| open == &id) {
                app.http.open_requests.push(id.clone());
            }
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
                return save_workspace(app);
            }
            Task::none()
        }
        HttpMsg::Send => super::http_run::send(app),
        HttpMsg::Sent(result) => {
            app.http.sending = false;
            app.http.send_cancel = None;
            let response = match result {
                Ok(response) => response,
                Err(error) => json!({"error": error}),
            };
            app.http.response = Some(response.clone());
            if let Ok(request) = serde_json::from_str::<Value>(&app.http.editor.text()) {
                let entry = json!({
                    "requestId": app.http.request_id,
                    "request": request,
                    "response": response,
                    "at": now_millis()
                });
                app.http.history.push(entry);
                if app.http.history.len() > dawsha_http::MACHINE_HISTORY_LIMIT {
                    app.http.history.remove(0);
                }
                return persist_history(app);
            }
            Task::none()
        }
        HttpMsg::CancelSend => {
            if let Some(cancel) = &app.http.send_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            Task::none()
        }
        HttpMsg::RunnerIterations(value) => {
            match value.parse::<usize>() {
                Ok(value) if (1..=10_000).contains(&value) => {
                    app.http.runner_iterations = Some(value);
                    app.http.error = None;
                }
                _ => app.http.error = Some("Iterations must be a number from 1 to 10000.".into()),
            }
            Task::none()
        }
        HttpMsg::RunnerDelay(value) => {
            match value.parse::<u64>() {
                Ok(value) if value <= 3_600_000 => {
                    app.http.runner_delay_ms = value;
                    app.http.error = None;
                }
                _ => app.http.error = Some("Delay must be a number from 0 to 3600000.".into()),
            }
            Task::none()
        }
        HttpMsg::RunnerStopOnFailure(value) => {
            app.http.runner_stop_on_failure = value;
            Task::none()
        }
        HttpMsg::RunnerToggleRequest(id) => {
            if app.http.runner_skipped.iter().any(|item| item == &id) {
                app.http.runner_skipped.retain(|item| item != &id);
            } else {
                app.http.runner_skipped.push(id);
            }
            Task::none()
        }
        HttpMsg::RunnerMoveRequest(id, up) => {
            if let Err(error) = super::http_run::move_runner_request(&mut app.http, &id, up) {
                app.http.error = Some(error);
            }
            Task::none()
        }
        HttpMsg::PickRunnerData => pick_runner_data(app),
        HttpMsg::RunnerDataPicked(result) => {
            match result {
                Ok(path) => app.http.runner_data_file = path,
                Err(error) => app.http.error = Some(error),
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
                if let Err(error) = manager.stop(&server.id) {
                    app.http.error = Some(error);
                    return Task::none();
                }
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

/// Handles HTTP workspace keyboard shortcuts before terminal input receives them.
pub(super) fn key(app: &mut super::App, event: &iced::keyboard::Event) -> Option<Task<super::Msg>> {
    let iced::keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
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
        iced::keyboard::Key::Character(value) if value.eq_ignore_ascii_case("w") => {
            HttpMsg::CloseRequest(app.http.request_id.clone()?)
        }
        iced::keyboard::Key::Character(value) if value.eq_ignore_ascii_case("e") => {
            let workspace = app.http.workspace.as_ref()?;
            let environments = workspace.get("environments").and_then(Value::as_array)?;
            if environments.is_empty() {
                return Some(Task::none());
            }
            let active = workspace.get("activeEnvironmentId").and_then(Value::as_str);
            let current = environments
                .iter()
                .position(|environment| environment.get("id").and_then(Value::as_str) == active);
            let next = current.map_or(0, |index| (index + 1) % environments.len());
            let id = environments
                .get(next)?
                .get("id")
                .and_then(Value::as_str)?
                .to_owned();
            HttpMsg::SetEnvironment(Some(id))
        }
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => HttpMsg::Send,
        _ => return None,
    };
    Some(update(app, action))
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
    } else {
        request[key] = Value::String(value.clone());
        if key == "method" {
            request["kind"] = Value::String("http".to_owned());
            app.http.request_kind = "http".to_owned();
        }
    }
    app.http.editor = text_editor::Content::with_text(&request.to_string());
    match key {
        "url" => app.http.request_url = value,
        "method" if value != "WS" => app.http.request_method = value,
        "name" => app.http.request_name = value,
        _ => {}
    }
    if key == "method" {
        app.http.method_menu_open = false;
    }
    app.http.error = None;
    Task::none()
}

fn paths(app: &super::App) -> (PathBuf, PathBuf, PathBuf) {
    let root = dawsha_http::workspace_root(app.settings.folder.as_deref());
    let data = dawsha_supervisor::paths::data_dir();
    (root, data.join("http-machine.json"), data.join("secrets"))
}

fn import_curl_file(app: &super::App) -> Task<super::Msg> {
    let root = dawsha_http::workspace_root(app.settings.folder.as_deref());
    Task::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Import cURL request")
                .set_directory(&root)
                .add_filter("Text", &["txt", "curl", "http"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            let path = file.path().to_path_buf();
            std::thread::spawn(move || {
                let canonical_root = root
                    .canonicalize()
                    .map_err(|_| "The HTTP workspace folder could not be resolved.".to_owned())?;
                let canonical_file = path
                    .canonicalize()
                    .map_err(|_| "The selected cURL file could not be resolved.".to_owned())?;
                if !canonical_file.starts_with(&canonical_root) {
                    return Err(
                        "The selected file must be inside the HTTP workspace folder.".into(),
                    );
                }
                let text = std::fs::read_to_string(canonical_file)
                    .map_err(|_| "The selected cURL file could not be read as UTF-8.".to_owned())?;
                dawsha_http::parse_curl(&text, false).map(|imported| imported.request)
            })
            .join()
            .unwrap_or_else(|_| Err("The cURL import worker stopped unexpectedly.".to_owned()))
            .map(Some)
        },
        |result| super::Msg::Http(HttpMsg::ImportedCurl(result)),
    )
}

fn pick_runner_data(app: &super::App) -> Task<super::Msg> {
    let root = dawsha_http::workspace_root(app.settings.folder.as_deref());
    Task::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Choose runner data file")
                .set_directory(&root)
                .add_filter("CSV or JSON", &["csv", "json"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            let path = file.path().to_path_buf();
            let result = std::thread::spawn(move || {
                let canonical_root = root
                    .canonicalize()
                    .map_err(|_| "The HTTP workspace folder could not be resolved.".to_owned())?;
                let canonical_file = path
                    .canonicalize()
                    .map_err(|_| "The runner data file could not be resolved.".to_owned())?;
                if !canonical_file.starts_with(&canonical_root) {
                    return Err(
                        "The runner data file must be inside the HTTP workspace folder.".into(),
                    );
                }
                Ok(canonical_file.to_string_lossy().into_owned())
            })
            .join()
            .unwrap_or_else(|_| {
                Err("The runner data file worker stopped unexpectedly.".to_owned())
            })?;
            Ok(Some(result))
        },
        |result| super::Msg::Http(HttpMsg::RunnerDataPicked(result)),
    )
}

fn import_curl_result(
    app: &mut super::App,
    result: Result<Option<Value>, String>,
) -> Task<super::Msg> {
    let mut request = match result {
        Ok(Some(request)) => request,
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
    let collections = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut);
    let Some(collections) = collections else {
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
        .find(|item| item.get("id").and_then(Value::as_str) == Some(&collection_id))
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
    app.http.request_id = Some(request_id);
    app.http.editor = text_editor::Content::with_text(&request.to_string());
    app.http.error = None;
    save_workspace(app)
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
            let history = machine_state
                .get("history")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let stored_layout = machine_state
                .get("httpLayout")
                .and_then(Value::as_str)
                .unwrap_or("side");
            let layout = if stored_layout == "stack" {
                HttpLayout::Stack
            } else {
                HttpLayout::Side
            };
            let code_open = machine_state
                .get("httpCodeOpen")
                .and_then(Value::as_bool)
                .unwrap_or(stored_layout == "code");
            Ok((workspace, cookies, history, layout, code_open))
        },
        |result| super::Msg::Http(HttpMsg::Loaded(result)),
    )
}

fn persist_history(app: &super::App) -> Task<super::Msg> {
    let history = app.http.history.clone();
    let (_, machine, secrets) = paths(app);
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let store = crate::secrets::WindowsSecretStore::new(secrets);
                let mut state = dawsha_http::load_machine_state(&machine, &store)?;
                state["history"] = Value::Array(history);
                dawsha_http::save_machine_state(&machine, &state, &store)
            })
            .join()
            .unwrap_or_else(|_| Err("The HTTP history worker stopped unexpectedly.".to_owned()))
        },
        |result| super::Msg::Http(HttpMsg::HistorySaved(result)),
    )
}

fn persist_layout(app: &super::App) -> Task<super::Msg> {
    let layout = match app.http.layout {
        HttpLayout::Side => "side",
        HttpLayout::Stack => "stack",
        HttpLayout::Code => "code",
    }
    .to_owned();
    let code_open = app.http.code_open;
    let (_, machine, secrets) = paths(app);
    Task::perform(
        async move {
            std::thread::spawn(move || {
                let store = crate::secrets::WindowsSecretStore::new(secrets);
                let mut state = dawsha_http::load_machine_state(&machine, &store)?;
                state["httpLayout"] = Value::String(layout);
                state["httpCodeOpen"] = Value::Bool(code_open);
                dawsha_http::save_machine_state(&machine, &state, &store)
            })
            .join()
            .unwrap_or_else(|_| Err("The HTTP layout worker stopped unexpectedly.".to_owned()))
        },
        |result| super::Msg::Http(HttpMsg::LayoutSaved(result)),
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
    let Some(mut workspace) = app.http.workspace.clone() else {
        return Task::none();
    };
    let Some(collection_id) = app.http.collection_id.clone() else {
        app.http.error = Some("Choose a collection before saving this request.".to_owned());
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
    let request_id = app
        .http
        .request_id
        .clone()
        .unwrap_or_else(|| fresh_id("request"));
    let existing_request_id = app.http.request_id.clone();
    let previous_id = if app.http.request_is_new {
        None
    } else {
        existing_request_id.as_deref()
    };
    request["id"] = Value::String(request_id.clone());
    let Some(collection) = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(&collection_id))
        })
    else {
        app.http.error = Some("The selected collection was not found.".to_owned());
        return Task::none();
    };
    if let Err(error) = dawsha_http::save_request(collection, previous_id, request.clone()) {
        app.http.error = Some(error);
        return Task::none();
    }
    app.http.request_id = Some(request_id.clone());
    app.http.request_is_new = false;
    if !app
        .http
        .open_requests
        .iter()
        .any(|open| open == &request_id)
    {
        app.http.open_requests.push(request_id);
    }
    app.http.editor = text_editor::Content::with_text(&request.to_string());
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
    if app.http.request_is_new {
        app.http.error = Some("Save the new request before creating a collection.".to_owned());
        return Task::none();
    }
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
        super::http_editor::select_first_request(&mut app.http);
    }
    save_workspace(app)
}

fn add_request(app: &mut super::App) -> Task<super::Msg> {
    if app.http.request_is_new {
        app.http.error = Some("Save the new request before creating another one.".to_owned());
        return Task::none();
    }
    let Some(workspace) = app.http.workspace.as_ref() else {
        return Task::none();
    };
    let collection_exists = workspace
        .get("collections")
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == app.http.collection_id.as_deref()
            })
        })
        .is_some();
    if !collection_exists {
        return Task::none();
    }
    let request = json!({"id":"draft","name":"New request","method":"GET","url":"","params":[],"headers":[],"auth":{"type":"inherit"},"body":{"type":"none","raw":""},"settings":{}});
    app.http.request_id = None;
    app.http.request_is_new = true;
    app.http.request_name = "New request".to_owned();
    app.http.request_url.clear();
    app.http.request_method = "GET".to_owned();
    app.http.request_kind = "http".to_owned();
    app.http.header_count = 0;
    app.http.response = None;
    app.http.request_tab = RequestSection::Params;
    app.http.editor = text_editor::Content::with_text(&request.to_string());
    app.http.script_editor = text_editor::Content::new();
    super::http_editor::select_section(&mut app.http);
    Task::none()
}

fn duplicate_request(app: &mut super::App, request_id: &str) -> Task<super::Msg> {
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
        app.http.error = Some("The selected collection was not found.".to_owned());
        return Task::none();
    };
    let Some(mut request) = collection
        .get("requests")
        .and_then(Value::as_object)
        .and_then(|items| items.get(request_id))
        .cloned()
    else {
        app.http.error = Some("The request could not be found.".to_owned());
        return Task::none();
    };
    let id = fresh_id("request");
    request["id"] = Value::String(id);
    let name = request
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Request")
        .to_owned();
    request["name"] = Value::String(format!("{name} copy"));
    if let Err(error) = dawsha_http::save_request(collection, None, request) {
        app.http.error = Some(error);
        return Task::none();
    }
    app.http.request_menu = None;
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
