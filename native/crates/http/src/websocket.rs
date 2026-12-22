//! Manages bounded text WebSocket connections and timestamped events.

use futures_util::stream::{self, Stream};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{http, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Maximum text message size accepted by a native HTTP WebSocket session.
pub const WS_MESSAGE_LIMIT: usize = 2 * 1024 * 1024;

/// Resolves enabled query rows onto a WebSocket URL using URL encoding.
pub fn ws_url_with_params(url: &str, params: &[Value]) -> Result<String, String> {
    let mut parsed =
        url::Url::parse(url).map_err(|_| "The WebSocket URL is invalid.".to_owned())?;
    for param in params
        .iter()
        .filter(|param| param.get("enabled").and_then(Value::as_bool) != Some(false))
    {
        if let (Some(key), Some(value)) = (
            param.get("key").and_then(Value::as_str),
            param.get("value").and_then(Value::as_str),
        ) {
            parsed.query_pairs_mut().append_pair(key, value);
        }
    }
    Ok(parsed.to_string())
}

/// One connected WebSocket whose incoming events can be consumed asynchronously.
pub struct WebSocketSession {
    /// Stable identifier used to match events to the request tab.
    pub id: String,
    socket: Mutex<Socket>,
    secrets: Vec<String>,
}

impl std::fmt::Debug for WebSocketSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("WebSocketSession")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// Produces WebSocket events until the connection closes or fails.
pub fn ws_events(
    session: std::sync::Arc<WebSocketSession>,
) -> impl Stream<Item = Value> + Send + 'static {
    stream::unfold(Some(session), |session| async move {
        let session = session?;
        let next = ws_next_event(&session).await.ok()?;
        let ended = matches!(
            next.get("kind").and_then(Value::as_str),
            Some("close" | "error")
        );
        Some((next, if ended { None } else { Some(session) }))
    })
}

/// Opens a `ws` or `wss` URL and emits an initial open event.
pub async fn ws_connect(
    url: &str,
    id: impl Into<String>,
) -> Result<(WebSocketSession, Value), String> {
    ws_connect_with_headers(url, id, &[], &[]).await
}

/// Opens a WebSocket with request headers and emits an initial open event.
pub async fn ws_connect_with_headers(
    url: &str,
    id: impl Into<String>,
    headers: &[(String, String)],
    secrets: &[String],
) -> Result<(WebSocketSession, Value), String> {
    let parsed = url::Url::parse(url).map_err(|_| "The WebSocket URL is invalid.".to_owned())?;
    if !["ws", "wss"].contains(&parsed.scheme()) || parsed.host_str().is_none() {
        return Err("WebSocket URL must use ws or wss".into());
    }
    let mut request = parsed
        .as_str()
        .into_client_request()
        .map_err(|_| "The WebSocket request is invalid.".to_owned())?;
    for (name, value) in headers {
        let name = http::header::HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| "A WebSocket header name is invalid.".to_owned())?;
        let value = http::header::HeaderValue::from_str(value)
            .map_err(|_| "A WebSocket header value is invalid.".to_owned())?;
        request.headers_mut().insert(name, value);
    }
    let (socket, _) = tokio_tungstenite::connect_async(request)
        .await
        .map_err(|_| "The WebSocket connection could not be opened.".to_owned())?;
    let session = WebSocketSession {
        id: id.into(),
        socket: Mutex::new(socket),
        secrets: secrets.to_vec(),
    };
    let opened = event(&session.id, "open", "Connected");
    Ok((session, opened))
}

/// Sends a text frame and returns the masked message-out event data.
pub async fn ws_send(session: &WebSocketSession, text: &str) -> Result<Value, String> {
    if text.len() > WS_MESSAGE_LIMIT {
        return Err("The WebSocket message exceeded the size limit.".into());
    }
    let mut socket = session.socket.lock().await;
    socket
        .send(Message::Text(text.to_owned().into()))
        .await
        .map_err(|_| "The WebSocket message could not be sent.".to_owned())?;
    Ok(event(
        &session.id,
        "message-out",
        &mask(text, &session.secrets),
    ))
}

/// Waits for the next text, close, or error event from a WebSocket session.
pub async fn ws_next_event(session: &WebSocketSession) -> Result<Value, String> {
    let mut socket = session.socket.lock().await;
    match socket.next().await {
        Some(Ok(Message::Text(text))) => Ok(event(
            &session.id,
            "message-in",
            &mask(text.as_str(), &session.secrets),
        )),
        Some(Ok(Message::Binary(bytes))) => Ok(event(
            &session.id,
            "message-in",
            &mask(&String::from_utf8_lossy(&bytes), &session.secrets),
        )),
        Some(Ok(Message::Close(frame))) => {
            let text = frame
                .map(|value| format!("{} {}", u16::from(value.code), value.reason))
                .unwrap_or_else(|| "1000".into());
            Ok(event(&session.id, "close", &mask(&text, &session.secrets)))
        }
        Some(Ok(_)) => ws_next_event_locked(&mut socket, &session.id, &session.secrets).await,
        Some(Err(_)) => Ok(event(
            &session.id,
            "error",
            "The WebSocket connection failed.",
        )),
        None => Ok(event(&session.id, "close", "1006")),
    }
}

async fn ws_next_event_locked(
    socket: &mut tokio::sync::MutexGuard<'_, Socket>,
    id: &str,
    secrets: &[String],
) -> Result<Value, String> {
    match socket.next().await {
        Some(Ok(Message::Text(text))) => Ok(event(id, "message-in", &mask(text.as_str(), secrets))),
        Some(Ok(Message::Binary(bytes))) => Ok(event(
            id,
            "message-in",
            &mask(&String::from_utf8_lossy(&bytes), secrets),
        )),
        Some(Ok(Message::Close(_))) | None => Ok(event(id, "close", "1000")),
        Some(Ok(_)) => Ok(event(id, "message-in", "")),
        Some(Err(_)) => Ok(event(id, "error", "The WebSocket connection failed.")),
    }
}

/// Closes a WebSocket session with a normal close frame.
pub async fn ws_close(session: &WebSocketSession) -> Result<Value, String> {
    let mut socket = session.socket.lock().await;
    socket
        .close(None)
        .await
        .map_err(|_| "The WebSocket connection could not be closed.".to_owned())?;
    Ok(event(&session.id, "close", "1000"))
}

fn event(id: &str, kind: &str, text: &str) -> Value {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default();
    json!({"connectionId":id,"kind":kind,"at":at,"text":text})
}

fn mask(text: &str, secrets: &[String]) -> String {
    let mut masked = text.to_owned();
    for secret in secrets.iter().filter(|secret| secret.len() >= 6) {
        masked = masked.replace(secret, "••••");
    }
    masked
}
