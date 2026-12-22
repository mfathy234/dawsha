//! Loopback HTTP and WebSocket server for paired phone browsers.

use crate::RemoteAuth;
use axum::extract::{
    ws::{Message, WebSocket, WebSocketUpgrade},
    DefaultBodyLimit, State,
};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

const COOKIE: &str = "dawsha_remote";
const MAX_BODY: usize = 16 * 1024;
const REMOTE_HTML: &[u8] = include_bytes!("../client/remote.html");
const REMOTE_JS: &[u8] = include_bytes!("../client/assets/remote-p7Zz5caD.js");
const CHAT_JS: &[u8] = include_bytes!("../client/assets/remoteChat-CABy6T2u.js");
const PAIRING_JS: &[u8] = include_bytes!("../client/assets/remotePairing-Or8lZu0T.js");
const REMOTE_CSS: &[u8] = include_bytes!("../client/assets/remote-C5QVmHdM.css");

/// Read and control operations the desktop exposes to paired remote clients.
pub trait RemoteState: Send + Sync + 'static {
    /// Returns the public state snapshot as JSON.
    fn snapshot(&self, device_id: &str, device_name: &str, permissions: Value) -> Value;
    /// Writes bounded input to an active agent session.
    fn write_terminal(&self, id: &str, input: &str) -> Result<(), String>;
    /// Supplies one bounded terminal output snapshot.
    fn terminal_output(&self, id: &str) -> Option<String>;
    /// Stops an active remote-managed session.
    fn stop_session(&self, id: &str) -> bool;
    /// Lists the sessions and configured projects visible to a paired phone.
    fn list_sessions(&self) -> Result<Value, String> {
        Err("Remote sessions are unavailable.".to_owned())
    }
    /// Starts or resumes a session after the server checks session permission.
    fn start_session(&self, _request: Value) -> Result<Value, String> {
        Err("Remote session start is unavailable.".to_owned())
    }
    /// Applies a bounded terminal size request.
    fn resize_terminal(&self, _id: &str, _cols: u16, _rows: u16) -> Result<(), String> {
        Err("Terminal resize is unavailable.".to_owned())
    }
    /// Reads the chat view for a session.
    fn read_chat(&self, _id: &str, _version: Option<&str>) -> Result<Value, String> {
        Err("Remote chat is unavailable.".to_owned())
    }
    /// Sends a bounded chat message after permission checks.
    fn send_chat(&self, _id: &str, _text: &str) -> Result<Value, String> {
        Err("Remote chat is unavailable.".to_owned())
    }
    /// Lists pending phone approvals.
    fn list_approvals(&self) -> Result<Value, String> {
        Err("Remote approvals are unavailable.".to_owned())
    }
    /// Identifies the specific permission needed to answer one approval.
    fn approval_permission(&self, _id: &str) -> Result<String, String> {
        Err("That approval is no longer available.".to_owned())
    }
    /// Answers a pending phone approval.
    fn answer_approval(&self, _request: Value) -> Result<Value, String> {
        Err("Remote approvals are unavailable.".to_owned())
    }
}

#[derive(Clone)]
struct Context {
    auth: RemoteAuth,
    state: Arc<dyn RemoteState>,
    expected_origin: Arc<Mutex<String>>,
    rates: Arc<Mutex<HashMap<String, (u64, u16)>>>,
}

/// Running loopback server and its bound address.
pub struct RemoteServer {
    /// The address clients can connect to on this machine.
    pub address: SocketAddr,
    expected_origin: Arc<Mutex<String>>,
    stop: Option<oneshot::Sender<()>>,
}

impl RemoteServer {
    /// Starts a server on the requested loopback address and ephemeral or explicit port.
    pub async fn start(
        address: SocketAddr,
        auth: RemoteAuth,
        state: Arc<dyn RemoteState>,
        _launch_secret: impl Into<Arc<str>>,
        expected_origin: impl Into<Arc<str>>,
    ) -> Result<Self, String> {
        if !address.ip().is_loopback() {
            return Err("Remote access can only bind to a loopback address.".to_owned());
        }
        let listener = TcpListener::bind(address).await.map_err(|error| {
            if error.kind() == std::io::ErrorKind::AddrInUse {
                "The remote access port is already in use. Close the other server or choose another port."
                    .to_owned()
            } else {
                "The remote access server could not start.".to_owned()
            }
        })?;
        let bound = listener
            .local_addr()
            .map_err(|_| "The remote access address is unavailable.".to_owned())?;
        let expected_origin = Arc::new(Mutex::new(expected_origin.into().to_string()));
        let context = Context {
            auth,
            state,
            expected_origin: expected_origin.clone(),
            rates: Arc::new(Mutex::new(HashMap::new())),
        };
        let app = Router::new()
            .route("/", get(client_root))
            .route("/dawsha/", get(client_root))
            .route("/assets/remote-p7Zz5caD.js", get(remote_js))
            .route("/assets/remoteChat-CABy6T2u.js", get(chat_js))
            .route("/assets/remotePairing-Or8lZu0T.js", get(pairing_js))
            .route("/assets/remote-C5QVmHdM.css", get(remote_css))
            .route("/dawsha/assets/remote-p7Zz5caD.js", get(remote_js))
            .route("/dawsha/assets/remoteChat-CABy6T2u.js", get(chat_js))
            .route("/dawsha/assets/remotePairing-Or8lZu0T.js", get(pairing_js))
            .route("/dawsha/assets/remote-C5QVmHdM.css", get(remote_css))
            .route("/dawsha/api/health", get(health))
            .route("/dawsha/api/pair", post(pair))
            .route("/dawsha/api/state", get(snapshot))
            .route("/dawsha/api/terminal/input", post(terminal_input))
            .route("/dawsha/api/terminal/output", get(terminal_output))
            .route("/dawsha/api/session/stop", post(stop_session))
            .route("/dawsha/api/terminal/resize", post(resize_terminal))
            .route("/dawsha/api/session", get(session_list).post(start_session))
            .route("/dawsha/api/logout", post(logout))
            .route("/dawsha/api/approvals", get(list_approvals))
            .route("/dawsha/api/approvals/answer", post(answer_approval))
            .route("/dawsha/api/chat", get(read_chat))
            .route("/dawsha/api/chat/send", post(send_chat))
            .fallback(not_found)
            .layer(DefaultBodyLimit::max(MAX_BODY))
            .with_state(context);
        let (stop, stopped) = oneshot::channel();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await;
        });
        Ok(Self {
            address: bound,
            expected_origin,
            stop: Some(stop),
        })
    }

    /// Changes the only browser origin accepted by the server after a tunnel address is ready.
    pub fn set_expected_origin(&self, origin: impl Into<String>) -> Result<(), String> {
        *self
            .expected_origin
            .lock()
            .map_err(|_| "Remote origin settings are unavailable.".to_owned())? = origin.into();
        Ok(())
    }

    /// Stops accepting requests and waits for the server task to close.
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn health() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({"ok":true,"app":"dawsha"})))
}

fn asset(
    context: &Context,
    body: &'static [u8],
    content_type: &'static str,
    cache: &'static str,
) -> Response {
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    let Ok(origin) = context.expected_origin.lock() else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Remote origin settings are unavailable.",
        );
    };
    let host = origin.strip_prefix("https://").unwrap_or(origin.as_str());
    if let Ok(policy) = HeaderValue::from_str(&format!("default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self' wss://{host}; img-src 'self' data:; font-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'")) {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

async fn client_root(State(context): State<Context>) -> Response {
    asset(
        &context,
        REMOTE_HTML,
        "text/html; charset=utf-8",
        "no-store",
    )
}
async fn remote_js(State(context): State<Context>) -> Response {
    asset(
        &context,
        REMOTE_JS,
        "text/javascript; charset=utf-8",
        "public, max-age=31536000, immutable",
    )
}
async fn chat_js(State(context): State<Context>) -> Response {
    asset(
        &context,
        CHAT_JS,
        "text/javascript; charset=utf-8",
        "public, max-age=31536000, immutable",
    )
}
async fn pairing_js(State(context): State<Context>) -> Response {
    asset(
        &context,
        PAIRING_JS,
        "text/javascript; charset=utf-8",
        "public, max-age=31536000, immutable",
    )
}
async fn remote_css(State(context): State<Context>) -> Response {
    asset(
        &context,
        REMOTE_CSS,
        "text/css; charset=utf-8",
        "public, max-age=31536000, immutable",
    )
}

async fn pair(
    State(context): State<Context>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !origin_allowed(&context, &headers, true) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some(code) = body.get("code").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "Invalid pairing request.");
    };
    let Some(name) = body.get("deviceName").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "Invalid pairing request.");
    };
    if code.chars().count() > 12 || name.chars().count() > 80 {
        return error(StatusCode::BAD_REQUEST, "Invalid pairing request.");
    }
    match context.auth.pair(code, name) {
        Ok(paired) => {
            let cookie = format!(
                "{COOKIE}={}; Path=/dawsha; Max-Age=2592000; HttpOnly; Secure; SameSite=Strict",
                paired.token
            );
            let mut response = Json(json!({"deviceId": paired.device.id})).into_response();
            if let Ok(value) = HeaderValue::from_str(&cookie) {
                response.headers_mut().insert(header::SET_COOKIE, value);
            }
            response
        }
        Err(message) => error(StatusCode::UNAUTHORIZED, &message),
    }
}

async fn snapshot(State(context): State<Context>, headers: HeaderMap) -> Response {
    if !origin_allowed(&context, &headers, false) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((token, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !rate_allowed(&context, &device.id, 40) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many requests. Try again shortly.",
        );
    }
    let permissions = json!({"read":true,"terminalInput":context.auth.can(&token,"messages"),"sessionControl":context.auth.can(&token,"sessions"),"approvals":context.auth.can(&token,"approvals"),"fullOutput":context.auth.can(&token,"fullOutput")});
    Json(
        context
            .state
            .snapshot(&device.id, &device.name, permissions),
    )
    .into_response()
}

async fn terminal_input(
    State(context): State<Context>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !origin_allowed(&context, &headers, false) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((token, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !context.auth.can(&token, "messages") {
        return error(
            StatusCode::FORBIDDEN,
            "Sending messages is turned off for phones in Dawsha settings.",
        );
    }
    if !rate_allowed(&context, &device.id, 600) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many terminal controls. Try again shortly.",
        );
    }
    let (Some(id), Some(input)) = (
        body.get("id").and_then(Value::as_str),
        body.get("data").and_then(Value::as_str),
    ) else {
        return error(StatusCode::BAD_REQUEST, "Invalid terminal request.");
    };
    if !valid_id(id) || input.chars().count() > 4096 {
        return error(StatusCode::BAD_REQUEST, "Invalid terminal request.");
    }
    match context.state.write_terminal(id, input) {
        Ok(()) => Json(json!({"ok":true})).into_response(),
        Err(message) => error(StatusCode::NOT_FOUND, &message),
    }
}

async fn terminal_output(
    State(context): State<Context>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if !origin_allowed(&context, &headers, false) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((token, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !context.auth.can(&token, "fullOutput") {
        return error(
            StatusCode::FORBIDDEN,
            "Full terminal output is turned off for phones in Dawsha settings.",
        );
    }
    if !rate_allowed(&context, &device.id, 30) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many terminal streams were opened recently.",
        );
    }
    ws.max_message_size(1024)
        .on_upgrade(move |socket| output_socket(socket, context, token))
}

async fn output_socket(mut socket: WebSocket, context: Context, token: String) {
    if context.auth.authorize(&token).is_none() {
        let _ = socket.send(Message::Close(None)).await;
        return;
    }
    loop {
        let received = tokio::select! {
            message = socket.recv() => message,
            _ = tokio::time::sleep(std::time::Duration::from_millis(250)) => {
                if context.auth.authorize(&token).is_none() || !context.auth.can(&token, "fullOutput") {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
                continue;
            }
        };
        let Some(Ok(message)) = received else {
            break;
        };
        if context.auth.authorize(&token).is_none() {
            let _ = socket.send(Message::Close(None)).await;
            break;
        }
        let Message::Text(text) = message else {
            continue;
        };
        let Ok(body) = serde_json::from_str::<Value>(&text) else {
            let _ = socket.send(Message::Close(None)).await;
            break;
        };
        let Some(id) = body
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| valid_id(id))
        else {
            let _ = socket.send(Message::Close(None)).await;
            break;
        };
        let Some(output) = context.state.terminal_output(id) else {
            let _ = socket.send(Message::Close(None)).await;
            break;
        };
        if socket
            .send(Message::Text(
                json!({"id":id,"output":output}).to_string().into(),
            ))
            .await
            .is_err()
        {
            break;
        }
    }
}

async fn stop_session(
    State(context): State<Context>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !origin_allowed(&context, &headers, false) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((token, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !context.auth.can(&token, "sessions") {
        return error(
            StatusCode::FORBIDDEN,
            "Remote session control is disabled in Dawsha settings.",
        );
    }
    if !rate_allowed(&context, &device.id, 5) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many session controls. Try again shortly.",
        );
    }
    let Some(id) = body
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| valid_id(id))
    else {
        return error(StatusCode::BAD_REQUEST, "Invalid session request.");
    };
    if context.state.stop_session(id) {
        Json(json!({"ok":true})).into_response()
    } else {
        error(
            StatusCode::NOT_FOUND,
            "That remote session is no longer active.",
        )
    }
}

async fn not_found() -> Response {
    error(StatusCode::NOT_FOUND, "Not found.")
}

async fn session_list(State(context): State<Context>, headers: HeaderMap) -> Response {
    if !origin_allowed(&context, &headers, true) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((_, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !rate_allowed(&context, &device.id, 40) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many requests. Try again shortly.",
        );
    }
    match context.state.list_sessions() {
        Ok(value) => Json(value).into_response(),
        Err(message) => error(StatusCode::SERVICE_UNAVAILABLE, &message),
    }
}

async fn start_session(
    State(context): State<Context>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !origin_allowed(&context, &headers, false) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((token, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !context.auth.can(&token, "sessions") {
        return error(
            StatusCode::FORBIDDEN,
            "Remote session control is disabled in Dawsha settings.",
        );
    }
    if !rate_allowed(&context, &device.id, 5) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many session starts. Try again shortly.",
        );
    }
    match context.state.start_session(body) {
        Ok(value) => Json(value).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

async fn resize_terminal(
    State(context): State<Context>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !origin_allowed(&context, &headers, false) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((token, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !context.auth.can(&token, "messages") {
        return error(
            StatusCode::FORBIDDEN,
            "Sending messages is turned off for phones in Dawsha settings.",
        );
    }
    if !rate_allowed(&context, &device.id, 600) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many terminal controls. Try again shortly.",
        );
    }
    let (Some(id), Some(cols), Some(rows)) = (
        body.get("id").and_then(Value::as_str),
        body.get("cols").and_then(Value::as_u64),
        body.get("rows").and_then(Value::as_u64),
    ) else {
        return error(StatusCode::BAD_REQUEST, "Invalid terminal size.");
    };
    if !valid_id(id) || !(2..=400).contains(&cols) || !(1..=200).contains(&rows) {
        return error(StatusCode::BAD_REQUEST, "Invalid terminal size.");
    }
    let (Ok(cols), Ok(rows)) = (u16::try_from(cols), u16::try_from(rows)) else {
        return error(StatusCode::BAD_REQUEST, "Invalid terminal size.");
    };
    match context.state.resize_terminal(id, cols, rows) {
        Ok(()) => Json(json!({"ok":true})).into_response(),
        Err(message) => error(StatusCode::NOT_FOUND, &message),
    }
}

async fn read_chat(
    State(context): State<Context>,
    headers: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    if !origin_allowed(&context, &headers, true) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((_, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !rate_allowed(&context, &device.id, 150) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many chat reads. Try again shortly.",
        );
    }
    let query = uri.query().unwrap_or_default();
    let value = |key: &str| {
        query.split('&').find_map(|part| {
            let (name, value) = part.split_once('=')?;
            (name == key).then(|| value.replace('+', " "))
        })
    };
    let Some(id) = value("id") else {
        return error(StatusCode::BAD_REQUEST, "Invalid session.");
    };
    if !valid_id(&id) {
        return error(StatusCode::BAD_REQUEST, "Invalid session.");
    }
    let version = value("version").filter(|item| item.chars().count() <= 256);
    match context.state.read_chat(&id, version.as_deref()) {
        Ok(value) => Json(value).into_response(),
        Err(message) => error(StatusCode::NOT_FOUND, &message),
    }
}

async fn send_chat(
    State(context): State<Context>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !origin_allowed(&context, &headers, false) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((token, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !context.auth.can(&token, "messages") {
        return error(
            StatusCode::FORBIDDEN,
            "Sending messages is turned off for phones in Dawsha settings.",
        );
    }
    if !rate_allowed(&context, &device.id, 30) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many messages. Try again shortly.",
        );
    }
    let (Some(id), Some(text)) = (
        body.get("id").and_then(Value::as_str),
        body.get("text").and_then(Value::as_str),
    ) else {
        return error(StatusCode::BAD_REQUEST, "Invalid chat message.");
    };
    if body
        .as_object()
        .is_some_and(|object| object.keys().any(|key| key != "id" && key != "text"))
    {
        return error(StatusCode::BAD_REQUEST, "Invalid chat message.");
    }
    if !valid_id(id) || text.trim().is_empty() || text.chars().count() > 4000 {
        return error(StatusCode::BAD_REQUEST, "Invalid chat message.");
    }
    match context.state.send_chat(id, text) {
        Ok(value) => Json(value).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

async fn list_approvals(State(context): State<Context>, headers: HeaderMap) -> Response {
    if !origin_allowed(&context, &headers, true) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((token, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !context.auth.can(&token, "approvals") {
        return error(
            StatusCode::FORBIDDEN,
            "Phone approvals are turned off in Dawsha settings.",
        );
    }
    if !rate_allowed(&context, &device.id, 120) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many approval requests. Try again shortly.",
        );
    }
    let commands = context.auth.can(&token, "commands");
    let answers = context.auth.can(&token, "answers");
    match context.state.list_approvals() {
        Ok(mut value) => {
            if let Some(items) = value.get_mut("items").and_then(Value::as_array_mut) {
                items.retain(|item| match item.get("kind").and_then(Value::as_str) {
                    Some("other") => answers,
                    Some("command" | "edit") => commands,
                    _ => false,
                });
            }
            Json(value).into_response()
        }
        Err(message) => error(StatusCode::SERVICE_UNAVAILABLE, &message),
    }
}

async fn answer_approval(
    State(context): State<Context>,
    headers: HeaderMap,
    Json(mut body): Json<Value>,
) -> Response {
    if !origin_allowed(&context, &headers, false) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((token, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !context.auth.can(&token, "approvals") {
        return error(
            StatusCode::FORBIDDEN,
            "Phone approvals are turned off in Dawsha settings.",
        );
    }
    if !rate_allowed(&context, &device.id, 60) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many approval answers. Try again shortly.",
        );
    }
    let Some(id) = body
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| valid_id(id))
    else {
        return error(StatusCode::BAD_REQUEST, "Invalid approval request.");
    };
    let valid_keys = body.as_object().is_some_and(|object| {
        object
            .keys()
            .all(|key| matches!(key.as_str(), "id" | "fingerprint" | "allow" | "reason"))
            && object
                .get("fingerprint")
                .and_then(Value::as_str)
                .is_some_and(|value| {
                    value.len() == 16
                        && value
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                })
            && object.get("allow").and_then(Value::as_bool).is_some()
            && object.get("reason").is_none_or(|value| {
                value
                    .as_str()
                    .is_some_and(|reason| reason.chars().count() <= 600)
            })
    });
    if !valid_keys {
        return error(StatusCode::BAD_REQUEST, "Invalid approval request.");
    }
    let permission = match context.state.approval_permission(id) {
        Ok(permission) if permission == "commands" || permission == "answers" => permission,
        Ok(_) => return error(StatusCode::BAD_REQUEST, "Invalid approval request."),
        Err(message) => return error(StatusCode::CONFLICT, &message),
    };
    if !context.auth.can(&token, &permission) {
        return error(
            StatusCode::FORBIDDEN,
            "This type of phone approval is turned off in Dawsha settings.",
        );
    }
    if let Some(object) = body.as_object_mut() {
        object.insert("device".to_owned(), Value::String(device.name));
    }
    match context.state.answer_approval(body) {
        Ok(value) => Json(value).into_response(),
        Err(message) => error(StatusCode::CONFLICT, &message),
    }
}

async fn logout(State(context): State<Context>, headers: HeaderMap) -> Response {
    if !origin_allowed(&context, &headers, false) {
        return error(StatusCode::FORBIDDEN, "This origin is not allowed.");
    }
    let Some((_, device)) = authorized(&context, &headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "Pair this browser with Dawsha to continue.",
        );
    };
    if !context.auth.revoke(&device.id) {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "This device could not be signed out. Try again.",
        );
    }
    let mut response = Json(json!({"ok":true})).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static(
            "dawsha_remote=; Path=/dawsha; Max-Age=0; HttpOnly; Secure; SameSite=Strict",
        ),
    );
    response
}

fn origin_allowed(context: &Context, headers: &HeaderMap, get_request: bool) -> bool {
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok());
    match origin {
        Some(value)
            if context
                .expected_origin
                .lock()
                .is_ok_and(|expected| value == expected.as_str()) =>
        {
            true
        }
        Some(_) => false,
        None => get_request,
    }
}

fn authorized(context: &Context, headers: &HeaderMap) -> Option<(String, crate::Device)> {
    let token = cookie(headers)?;
    let device = context.auth.authorize(&token)?;
    Some((token, device))
}

fn cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            (name == COOKIE).then(|| value.to_owned())
        })
}

fn rate_allowed(context: &Context, id: &str, limit: u16) -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        });
    let Ok(mut rates) = context.rates.lock() else {
        return false;
    };
    let entry = rates.entry(id.to_owned()).or_insert((now, 0));
    if now.saturating_sub(entry.0) >= 60_000 {
        *entry = (now, 0);
    }
    if entry.1 >= limit {
        return false;
    }
    entry.1 = entry.1.saturating_add(1);
    true
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn error(status: StatusCode, message: &str) -> Response {
    let mut response = (status, Json(json!({"error":message}))).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}
