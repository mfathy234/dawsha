//! One DAP connection: numbers requests, matches responses, and hands events and reverse requests to listeners (dap/client.ts).
//! A reader thread parses frames and resolves responses; a dispatcher thread runs event and reverse-request handlers in order,
//! so a handler may send a request and wait for its answer without blocking the reader.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use super::framing::{encode_message, FrameParser};

/// How long a request may wait for its answer.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const STOPPED: &str = "The debug adapter stopped.";
const NOT_RUNNING: &str = "The debug adapter is not running.";
const READ_CHUNK: usize = 8192;

/// An event from the adapter.
#[derive(Debug, Clone, PartialEq)]
pub struct DapEvent {
    pub event: String,
    pub body: Value,
}

/// Answers a reverse request from the adapter: the body on success, or the message to refuse with.
pub type ReverseHandler = Arc<dyn Fn(&Value) -> Result<Value, String> + Send + Sync>;
/// Receives each event.
pub type EventListener = Arc<dyn Fn(DapEvent) + Send + Sync>;
/// Receives the end of the connection, with the error when there was one.
pub type CloseListener = Arc<dyn Fn(Option<String>) + Send + Sync>;

struct Pending {
    command: String,
    tx: Sender<Result<Value, String>>,
}

enum Incoming {
    Event(DapEvent),
    Reverse(Value),
}

struct Inner {
    writer: Mutex<Box<dyn Write + Send>>,
    seq: AtomicI64,
    closed: AtomicBool,
    timeout: Duration,
    pending: Mutex<HashMap<i64, Pending>>,
    events: Mutex<Vec<EventListener>>,
    closers: Mutex<Vec<CloseListener>>,
    reverse: Mutex<HashMap<String, ReverseHandler>>,
    close_transport: Arc<dyn Fn() + Send + Sync>,
}

/// A DAP connection over a reader and a writer. Cloning shares the connection.
#[derive(Clone)]
pub struct DapClient {
    inner: Arc<Inner>,
}

impl DapClient {
    /// Starts reading `reader` and writing to `writer`. `close_transport` runs when the client is closed on purpose.
    pub fn connect(
        reader: Box<dyn Read + Send>,
        writer: Box<dyn Write + Send>,
        close_transport: Arc<dyn Fn() + Send + Sync>,
        timeout: Duration,
    ) -> Self {
        let inner = Arc::new(Inner {
            writer: Mutex::new(writer),
            seq: AtomicI64::new(1),
            closed: AtomicBool::new(false),
            timeout,
            pending: Mutex::new(HashMap::new()),
            events: Mutex::new(Vec::new()),
            closers: Mutex::new(Vec::new()),
            reverse: Mutex::new(HashMap::new()),
            close_transport,
        });
        let (tx, rx) = channel::<Incoming>();
        let dispatch = Arc::clone(&inner);
        thread::spawn(move || {
            for item in rx {
                dispatch_item(&dispatch, item);
            }
        });
        let reading = Arc::clone(&inner);
        thread::spawn(move || read_loop(reading, reader, tx));
        Self { inner }
    }

    /// True once the connection has ended.
    pub fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::SeqCst)
    }

    /// Adds a listener for adapter events.
    pub fn on_event(&self, listener: EventListener) {
        lock(&self.inner.events).push(listener);
    }

    /// Adds a listener for the end of the connection.
    pub fn on_close(&self, listener: CloseListener) {
        lock(&self.inner.closers).push(listener);
    }

    /// Answers reverse requests named `command`.
    pub fn on_reverse(&self, command: &str, handler: ReverseHandler) {
        lock(&self.inner.reverse).insert(command.to_string(), handler);
    }

    /// Sends a request and waits for its answer (or the default timeout).
    pub fn request(&self, command: &str, args: Option<Value>) -> Result<Value, String> {
        self.request_within(command, args, self.inner.timeout)
    }

    /// Sends a request and waits up to `timeout` for its answer.
    pub fn request_within(
        &self,
        command: &str,
        args: Option<Value>,
        timeout: Duration,
    ) -> Result<Value, String> {
        if self.is_closed() {
            return Err(NOT_RUNNING.to_string());
        }
        let seq = self.inner.seq.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = channel();
        lock(&self.inner.pending).insert(
            seq,
            Pending {
                command: command.to_string(),
                tx,
            },
        );
        let mut message = json!({ "seq": seq, "type": "request", "command": command });
        if let (Some(args), Some(object)) = (args, message.as_object_mut()) {
            object.insert("arguments".to_string(), args);
        }
        if let Err(error) = write_frame(&self.inner, &message) {
            lock(&self.inner.pending).remove(&seq);
            return Err(error);
        }
        match rx.recv_timeout(timeout) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => {
                lock(&self.inner.pending).remove(&seq);
                Err(format!(
                    "The debug adapter did not answer {command} in {} seconds.",
                    timeout.as_secs_f64().round() as u64
                ))
            }
            Err(RecvTimeoutError::Disconnected) => Err(STOPPED.to_string()),
        }
    }

    /// Ends the connection on purpose: pending requests fail, listeners hear it, and the transport is closed.
    pub fn close(&self) {
        shut(&self.inner, None);
        (self.inner.close_transport)();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_frame(inner: &Inner, message: &Value) -> Result<(), String> {
    let bytes = encode_message(message);
    let mut writer = lock(&inner.writer);
    writer
        .write_all(&bytes)
        .and_then(|()| writer.flush())
        .map_err(|error| format!("The debug adapter did not accept a message: {error}"))
}

fn shut(inner: &Inner, error: Option<String>) {
    if inner.closed.swap(true, Ordering::SeqCst) {
        return;
    }
    let drained: Vec<Pending> = lock(&inner.pending)
        .drain()
        .map(|(_, entry)| entry)
        .collect();
    for entry in drained {
        let _ = entry
            .tx
            .send(Err(error.clone().unwrap_or_else(|| STOPPED.to_string())));
    }
    let closers: Vec<CloseListener> = lock(&inner.closers).clone();
    for listener in closers {
        listener(error.clone());
    }
}

fn read_loop(inner: Arc<Inner>, mut reader: Box<dyn Read + Send>, tx: Sender<Incoming>) {
    let mut parser = FrameParser::new();
    let mut buffer = vec![0u8; READ_CHUNK];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return shut(&inner, None),
            Ok(read) => {
                for frame in parser.push(&buffer[..read]) {
                    match frame {
                        Ok(message) => route(&inner, &tx, message),
                        Err(error) => return shut(&inner, Some(error)),
                    }
                }
            }
            Err(error) => return shut(&inner, Some(error.to_string())),
        }
        if inner.closed.load(Ordering::SeqCst) {
            return;
        }
    }
}

fn route(inner: &Inner, tx: &Sender<Incoming>, message: Value) {
    match message.get("type").and_then(Value::as_str) {
        Some("response") => resolve(inner, &message),
        Some("event") => {
            let event = DapEvent {
                event: message
                    .get("event")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                body: message.get("body").cloned().unwrap_or_else(|| json!({})),
            };
            let _ = tx.send(Incoming::Event(event));
        }
        Some("request") => {
            let _ = tx.send(Incoming::Reverse(message));
        }
        _ => {}
    }
}

fn resolve(inner: &Inner, message: &Value) {
    let Some(request_seq) = message.get("request_seq").and_then(Value::as_i64) else {
        return;
    };
    let Some(entry) = lock(&inner.pending).remove(&request_seq) else {
        return;
    };
    let answer = if message
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        Ok(message.get("body").cloned().unwrap_or_else(|| json!({})))
    } else {
        Err(message
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("{} failed.", entry.command)))
    };
    let _ = entry.tx.send(answer);
}

fn dispatch_item(inner: &Inner, item: Incoming) {
    match item {
        Incoming::Event(event) => {
            let listeners: Vec<EventListener> = lock(&inner.events).clone();
            for listener in listeners {
                listener(event.clone());
            }
        }
        Incoming::Reverse(request) => answer(inner, &request),
    }
}

fn answer(inner: &Inner, request: &Value) {
    let command = request
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let args = request
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let handler = lock(&inner.reverse).get(&command).cloned();
    let (success, body, message) = match handler {
        None => (
            false,
            json!({}),
            Some(format!("{command} is not supported.")),
        ),
        Some(handler) => match handler(&args) {
            Ok(body) => (true, if body.is_null() { json!({}) } else { body }, None),
            Err(error) => (false, json!({}), Some(error)),
        },
    };
    if inner.closed.load(Ordering::SeqCst) {
        return;
    }
    let seq = inner.seq.fetch_add(1, Ordering::SeqCst);
    let mut reply = json!({
        "seq": seq,
        "type": "response",
        "request_seq": request.get("seq").cloned().unwrap_or(Value::Null),
        "command": command,
        "success": success,
        "body": body,
    });
    if let (Some(text), Some(object)) = (message, reply.as_object_mut()) {
        object.insert("message".to_string(), Value::String(text));
    }
    let _ = write_frame(inner, &reply);
}
