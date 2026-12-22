//! Manages bounded text WebSocket connections and timestamped events.

use crate::mask_text;
use futures_util::future::{select, Either};
use futures_util::stream::{self, SplitSink, SplitStream, Stream};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::pin::pin;
use tokio::net::TcpStream;
use tokio::sync::{Mutex, Notify};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{http, Message};
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const RECEIVE_LIMIT: usize = 10 * 1024 * 1024;

/// How a WebSocket handshake is made.
#[derive(Debug, Clone, Copy)]
pub struct SocketOptions {
    /// Certificates are checked.
    pub verify: bool,
    /// The handshake fails after this long.
    pub timeout_ms: u64,
}

impl Default for SocketOptions {
    fn default() -> Self {
        Self {
            verify: true,
            timeout_ms: 30_000,
        }
    }
}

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
    // Separate halves: a reader waiting for a frame never blocks a send or a close.
    writer: Mutex<SplitSink<Socket, Message>>,
    reader: Mutex<SplitStream<Socket>>,
    closed: Notify,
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
    ws_connect_with_options(url, id, headers, secrets, SocketOptions::default()).await
}

/// Opens a WebSocket with the request's headers, certificate rule and handshake timeout.
pub async fn ws_connect_with_options(
    url: &str,
    id: impl Into<String>,
    headers: &[(String, String)],
    secrets: &[String],
    options: SocketOptions,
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
    let failed = || "The WebSocket connection could not be opened.".to_owned();
    let connector = if options.verify {
        None
    } else {
        let tls = native_tls::TlsConnector::builder()
            .danger_accept_invalid_certs(true)
            .danger_accept_invalid_hostnames(true)
            .build()
            .map_err(|_| failed())?;
        Some(Connector::NativeTls(tls))
    };
    let config = WebSocketConfig::default().max_message_size(Some(RECEIVE_LIMIT));
    let handshake =
        tokio_tungstenite::connect_async_tls_with_config(request, Some(config), false, connector);
    let wait = std::time::Duration::from_millis(options.timeout_ms.max(1));
    let (socket, _) = tokio::time::timeout(wait, handshake)
        .await
        .map_err(|_| "The WebSocket handshake timed out.".to_owned())?
        .map_err(|_| failed())?;
    let (writer, reader) = socket.split();
    let session = WebSocketSession {
        id: id.into(),
        writer: Mutex::new(writer),
        reader: Mutex::new(reader),
        closed: Notify::new(),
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
    let mut writer = session.writer.lock().await;
    writer
        .send(Message::Text(text.to_owned().into()))
        .await
        .map_err(|_| "The WebSocket message could not be sent.".to_owned())?;
    Ok(event(
        &session.id,
        "message-out",
        &mask_text(text, &session.secrets),
    ))
}

/// Waits for the next text, close, or error event from a WebSocket session.
pub async fn ws_next_event(session: &WebSocketSession) -> Result<Value, String> {
    let mut reader = session.reader.lock().await;
    loop {
        let next = match select(reader.next(), pin!(session.closed.notified())).await {
            Either::Left((next, _)) => next,
            Either::Right(_) => return Ok(event(&session.id, "close", "1000")),
        };
        let shown = |text: &str| mask_text(text, &session.secrets);
        return Ok(match next {
            Some(Ok(Message::Text(text))) => {
                event(&session.id, "message-in", &shown(text.as_str()))
            }
            Some(Ok(Message::Binary(bytes))) => event(
                &session.id,
                "message-in",
                &shown(&String::from_utf8_lossy(&bytes)),
            ),
            Some(Ok(Message::Close(frame))) => {
                let text = frame
                    .map(|value| format!("{} {}", u16::from(value.code), value.reason))
                    .unwrap_or_else(|| "1000".into());
                event(&session.id, "close", &shown(&text))
            }
            Some(Ok(_)) => continue,
            Some(Err(_)) => event(&session.id, "error", "The WebSocket connection failed."),
            None => event(&session.id, "close", "1006"),
        });
    }
}

/// Closes a WebSocket session with a normal close frame and stops its reader.
pub async fn ws_close(session: &WebSocketSession) -> Result<Value, String> {
    session.closed.notify_one();
    let mut writer = session.writer.lock().await;
    writer
        .close()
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
