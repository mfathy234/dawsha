//! The two sockets the page listens on: one terminal's screen and the list of prompts. Each ends at
//! once when the device, its permission, the tunnel or the server goes away.

use crate::api::{bad, valid_id};
use crate::api_control::visible;
use crate::server::{error, Context};
use crate::TerminalScreen;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::response::Response;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::{interval, timeout, MissedTickBehavior};

const MAX_OUTPUTS: usize = 8;
const MAX_APPROVAL_SOCKETS: usize = 4;
const CHUNK_CHARS: usize = 8192;
const HEARTBEAT: Duration = Duration::from_secs(15);
const SEND_TIMEOUT: Duration = Duration::from_secs(10);

/// One of the limited socket places, given back when the socket ends.
struct Place(Arc<AtomicUsize>);

impl Place {
    fn take(count: &Arc<AtomicUsize>, limit: usize) -> Result<Self, Response> {
        count
            .try_update(Ordering::AcqRel, Ordering::Acquire, |open| {
                (open < limit).then_some(open + 1)
            })
            .map(|_| Self(count.clone()))
            .map_err(|_| error(StatusCode::TOO_MANY_REQUESTS, "Too many open streams."))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

enum Feed {
    Output {
        id: String,
        shown: Option<TerminalScreen>,
    },
    Approvals {
        key: Option<String>,
    },
}

impl Feed {
    fn permission(&self) -> (&'static str, &'static str) {
        match self {
            Self::Output { .. } => ("fullOutput", "Full output is turned off"),
            Self::Approvals { .. } => ("approvals", "Approvals are turned off"),
        }
    }

    fn pace(&self) -> Duration {
        match self {
            Self::Output { .. } => Duration::from_millis(100),
            Self::Approvals { .. } => Duration::from_secs(1),
        }
    }

    /// The frames to send now; the second value ends the socket.
    async fn next(&mut self, context: &Context, token: &str) -> (Vec<Value>, bool) {
        match self {
            Self::Output { id, shown } => {
                let session = id.clone();
                let screen = context
                    .call(move |state| state.terminal_screen(&session))
                    .await;
                match screen {
                    Ok(Some(screen)) => {
                        let frames = output_frames(shown.as_ref(), &screen);
                        *shown = Some(screen);
                        (frames, false)
                    }
                    _ => (vec![frame("closed", json!({}))], true),
                }
            }
            Self::Approvals { key } => {
                let Ok(Ok(payload)) = context.call(|state| state.list_approvals()).await else {
                    return (Vec::new(), true);
                };
                let payload = visible(
                    payload,
                    context.auth.can(token, "commands"),
                    context.auth.can(token, "answers"),
                );
                let next = approvals_key(&payload);
                if key.as_ref() == Some(&next) {
                    return (Vec::new(), false);
                }
                *key = Some(next);
                (vec![frame("approvals", payload)], false)
            }
        }
    }
}

fn frame(event: &str, data: Value) -> Value {
    json!({"event": event, "data": data})
}

fn approvals_key(payload: &Value) -> String {
    let items = payload["items"].as_array().map(|items| {
        items
            .iter()
            .map(|item| json!([item["id"], item["fingerprint"], item["canAllow"]]))
            .collect::<Vec<_>>()
    });
    json!([items, payload["history"][0]["id"], payload["notify"]]).to_string()
}

fn redraw(screen: &TerminalScreen) -> String {
    format!(
        "\u{1b}[0m\u{1b}[2J\u{1b}[H{}{}",
        screen.lines.join("\r\n"),
        screen.cursor
    )
}

/// The whole screen first; afterwards only a new size or the rows that changed.
fn output_frames(shown: Option<&TerminalScreen>, screen: &TerminalScreen) -> Vec<Value> {
    let Some(shown) = shown else {
        let mut data = screen.info.clone();
        data["output"] = Value::String(redraw(screen));
        data["cols"] = json!(screen.cols);
        data["rows"] = json!(screen.rows);
        return vec![frame("snapshot", data)];
    };
    let mut frames = Vec::new();
    let resized = (shown.cols, shown.rows) != (screen.cols, screen.rows);
    let output = if resized {
        frames.push(frame(
            "resize",
            json!({"cols": screen.cols, "rows": screen.rows}),
        ));
        redraw(screen)
    } else if shown.lines == screen.lines && shown.cursor == screen.cursor {
        return frames;
    } else {
        let mut output = String::new();
        for (row, line) in screen.lines.iter().enumerate() {
            if shown.lines.get(row) != Some(line) {
                output.push_str(&format!("\u{1b}[{};1H\u{1b}[0m\u{1b}[2K{line}", row + 1));
            }
        }
        output.push_str(&screen.cursor);
        output
    };
    let chars = output.chars().collect::<Vec<_>>();
    for chunk in chars.chunks(CHUNK_CHARS) {
        let text = chunk.iter().collect::<String>();
        frames.push(frame("output", Value::String(text)));
    }
    frames
}

async fn send(socket: &mut WebSocket, message: Message) -> bool {
    matches!(
        timeout(SEND_TIMEOUT, socket.send(message)).await,
        Ok(Ok(()))
    )
}

async fn close(socket: &mut WebSocket, code: u16, reason: &'static str) {
    let frame = CloseFrame {
        code,
        reason: reason.into(),
    };
    send(socket, Message::Close(Some(frame))).await;
}

/// Ends the socket with an event when the device may no longer listen. Returns false then.
async fn still_allowed(
    socket: &mut WebSocket,
    context: &Context,
    token: &str,
    feed: &Feed,
) -> bool {
    if *context.stopped.borrow() {
        close(socket, 1001, "Remote Access stopped").await;
        return false;
    }
    let (permission, off) = feed.permission();
    let (event, reason) = if context.auth.authorize(token).is_none() {
        ("revoked", "Device revoked")
    } else if !context.auth.can(token, permission) {
        ("denied", off)
    } else {
        return true;
    };
    send(
        socket,
        Message::Text(frame(event, json!({})).to_string().into()),
    )
    .await;
    close(socket, 1008, reason).await;
    false
}

async fn run(
    mut socket: WebSocket,
    context: Context,
    token: String,
    mut feed: Feed,
    _place: Place,
) {
    let mut changes = context.auth.changes();
    let mut stopped = context.stopped.clone();
    let mut host = context.host.clone();
    let current_host = host.borrow_and_update().clone();
    let mut poll = interval(feed.pace());
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut heartbeat = interval(HEARTBEAT);
    let mut heard = Instant::now();
    while still_allowed(&mut socket, &context, &token, &feed).await {
        if *host.borrow() != current_host {
            close(&mut socket, 1001, "Remote Access stopped").await;
            break;
        }
        tokio::select! {
            biased;
            _ = stopped.changed() => {
                close(&mut socket, 1001, "Remote Access stopped").await;
                break;
            }
            _ = changes.changed() => {}
            _ = host.changed() => {}
            message = socket.recv() => match message {
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => heard = Instant::now(),
                Some(Ok(Message::Text(_) | Message::Binary(_))) => {
                    close(&mut socket, 1008, "This socket does not accept commands").await;
                    break;
                }
                _ => break,
            },
            _ = heartbeat.tick() => {
                if heard.elapsed() > HEARTBEAT * 2
                    || !send(&mut socket, Message::Ping(Vec::new().into())).await
                {
                    break;
                }
            }
            _ = poll.tick() => {
                let (frames, ended) = feed.next(&context, &token).await;
                // The window may have taken a while: check again before anything leaves.
                if !still_allowed(&mut socket, &context, &token, &feed).await {
                    break;
                }
                for value in frames {
                    if !send(&mut socket, Message::Text(value.to_string().into())).await {
                        return;
                    }
                }
                if ended {
                    close(&mut socket, 1000, "Terminal ended").await;
                    break;
                }
            }
        }
    }
}

fn open(
    context: &Context,
    headers: &HeaderMap,
    permission: &str,
    operation: &'static str,
) -> Result<String, Response> {
    if !headers.contains_key(header::ORIGIN) {
        return Err(error(
            StatusCode::FORBIDDEN,
            "A same-origin request is required.",
        ));
    }
    let (token, device) = context.authorized(headers)?;
    if !context.auth.can(&token, permission) {
        return Err(error(
            StatusCode::FORBIDDEN,
            "That is turned off for phones in Dawsha settings.",
        ));
    }
    context.rate(&device.id, operation, 30)?;
    Ok(token)
}

pub(crate) async fn output(
    State(context): State<Context>,
    headers: HeaderMap,
    uri: Uri,
    ws: WebSocketUpgrade,
) -> Result<Response, Response> {
    let token = open(&context, &headers, "fullOutput", "stream")?;
    let id = uri
        .query()
        .unwrap_or_default()
        .split('&')
        .find_map(|part| part.strip_prefix("id="))
        .filter(|id| valid_id(id))
        .ok_or_else(|| bad("Invalid session."))?
        .to_owned();
    let place = Place::take(&context.outputs, MAX_OUTPUTS)?;
    let feed = Feed::Output { id, shown: None };
    Ok(ws
        .max_message_size(1024)
        .on_upgrade(move |socket| run(socket, context, token, feed, place)))
}

pub(crate) async fn approvals(
    State(context): State<Context>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response, Response> {
    let token = open(&context, &headers, "approvals", "approvals-stream")?;
    let place = Place::take(&context.approvals, MAX_APPROVAL_SOCKETS)?;
    let feed = Feed::Approvals { key: None };
    Ok(ws
        .max_message_size(1024)
        .on_upgrade(move |socket| run(socket, context, token, feed, place)))
}
