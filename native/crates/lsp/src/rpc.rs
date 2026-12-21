//! JSON-RPC 2.0 over a pair of byte streams: requests with ids, cancellation, and messages a server sends to the client.

use crate::framing::{encode, read_frame};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

/// The code a server or client uses for a cancelled request.
pub const REQUEST_CANCELLED: i64 = -32800;
/// The code a server uses when a request's document changed under it.
pub const CONTENT_MODIFIED: i64 = -32801;

/// An error answer to a request, or a local failure such as a closed connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcError {
    pub code: Option<i64>,
    pub message: String,
}

impl RpcError {
    /// Whether the error means the request was cancelled, by the client or by the server.
    pub fn is_cancelled(&self) -> bool {
        matches!(self.code, Some(REQUEST_CANCELLED | CONTENT_MODIFIED))
    }
}

/// The answer to one request: its result, or the error.
pub type Reply = Result<Value, RpcError>;

/// A message from the server that is not an answer to one of our requests.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Notification {
        method: String,
        params: Value,
    },
    Request {
        id: Value,
        method: String,
        params: Value,
    },
}

/// Answers the server's requests (returns the result) and takes its notifications (the result is ignored).
pub type Handler = Arc<dyn Fn(Incoming) -> Value + Send + Sync>;
/// Runs once when the server's output ends, so the owner can tear the server down.
pub type OnClose = Box<dyn FnOnce() + Send>;

struct Shared {
    writer: Mutex<Box<dyn Write + Send>>,
    pending: Mutex<HashMap<i64, Sender<Reply>>>,
    next_id: AtomicI64,
    closed: AtomicBool,
}

/// One JSON-RPC connection. Cloning shares the connection; the reader thread ends when the server's output ends.
#[derive(Clone)]
pub struct Rpc {
    shared: Arc<Shared>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_message(shared: &Shared, message: &Value) -> Result<(), String> {
    let mut writer = lock(&shared.writer);
    writer
        .write_all(&encode(message))
        .and_then(|()| writer.flush())
        .map_err(|_| "The language server is not accepting messages.".to_string())
}

fn fail_all(shared: &Shared, message: &str) {
    for (_, sender) in lock(&shared.pending).drain() {
        let _ = sender.send(Err(RpcError {
            code: None,
            message: message.to_string(),
        }));
    }
}

fn answer_of(message: &Value) -> Reply {
    match message.get("error") {
        Some(error) => Err(RpcError {
            code: error.get("code").and_then(Value::as_i64),
            message: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("The language server could not answer.")
                .chars()
                .take(300)
                .collect(),
        }),
        None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
    }
}

fn dispatch(shared: &Shared, handler: &Handler, message: Value) {
    let method = message
        .get("method")
        .and_then(Value::as_str)
        .map(str::to_string);
    let id = message.get("id").cloned();
    match (method, id) {
        (Some(method), Some(id)) => {
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            let result = handler(Incoming::Request {
                id: id.clone(),
                method,
                params,
            });
            let _ = write_message(
                shared,
                &json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            );
        }
        (Some(method), None) => {
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            handler(Incoming::Notification { method, params });
        }
        (None, Some(id)) => {
            let sender = id
                .as_i64()
                .and_then(|number| lock(&shared.pending).remove(&number));
            if let Some(sender) = sender {
                let _ = sender.send(answer_of(&message));
            }
        }
        (None, None) => {}
    }
}

impl Rpc {
    /// Starts the reader thread over `input` (what the server writes) and writes to `output` (what the server reads).
    pub fn connect(
        input: Box<dyn Read + Send>,
        output: Box<dyn Write + Send>,
        handler: Handler,
        on_close: OnClose,
    ) -> Rpc {
        let shared = Arc::new(Shared {
            writer: Mutex::new(output),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicI64::new(1),
            closed: AtomicBool::new(false),
        });
        let reader_shared = Arc::clone(&shared);
        thread::spawn(move || {
            let mut reader = BufReader::new(input);
            while let Ok(Some(message)) = read_frame(&mut reader) {
                dispatch(&reader_shared, &handler, message);
            }
            reader_shared.closed.store(true, Ordering::SeqCst);
            fail_all(&reader_shared, "The language server closed the connection.");
            on_close();
        });
        Rpc { shared }
    }

    /// Whether the server's output has ended.
    pub fn is_closed(&self) -> bool {
        self.shared.closed.load(Ordering::SeqCst)
    }

    /// Sends a request and returns its id with the receiver for the answer.
    pub fn request(&self, method: &str, params: Value) -> Result<(i64, Receiver<Reply>), String> {
        let id = self.shared.next_id.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = channel();
        lock(&self.shared.pending).insert(id, sender);
        if self.is_closed() {
            lock(&self.shared.pending).remove(&id);
            return Err("The language server closed the connection.".to_string());
        }
        if let Err(error) = write_message(
            &self.shared,
            &json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
        ) {
            lock(&self.shared.pending).remove(&id);
            return Err(error);
        }
        Ok((id, receiver))
    }

    /// Sends a notification, which has no answer.
    pub fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        write_message(
            &self.shared,
            &json!({ "jsonrpc": "2.0", "method": method, "params": params }),
        )
    }

    /// Cancels a request: the waiting caller gets a cancelled error at once, and the server is told with `$/cancelRequest`.
    pub fn cancel(&self, id: i64) {
        if let Some(sender) = lock(&self.shared.pending).remove(&id) {
            let _ = sender.send(Err(RpcError {
                code: Some(REQUEST_CANCELLED),
                message: "The request was cancelled.".to_string(),
            }));
        }
        let _ = self.notify("$/cancelRequest", json!({ "id": id }));
    }
}

/// Waits for an answer for at most `timeout`. None on timeout; a dropped sender reads as a closed connection.
pub fn wait_for(receiver: &Receiver<Reply>, timeout: Duration) -> Option<Reply> {
    match receiver.recv_timeout(timeout) {
        Ok(reply) => Some(reply),
        Err(RecvTimeoutError::Timeout) => None,
        Err(RecvTimeoutError::Disconnected) => Some(Err(RpcError {
            code: None,
            message: "The language server closed the connection.".to_string(),
        })),
    }
}
