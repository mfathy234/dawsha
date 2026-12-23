//! Local loopback mock servers that answer with saved HTTP examples.

use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LOG_LIMIT: usize = 200;
const BODY_LIMIT: usize = 10 * 1024 * 1024;
type CollectionLoader = dyn Fn(&str) -> Result<Value, String> + Send + Sync;
type HitCallback = dyn Fn(&str, MockHit) + Send + Sync;

/// Saved local mock server configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct MockServer {
    /// Stable server id.
    pub id: String,
    /// Visible server name.
    pub name: String,
    /// Source collection id.
    pub collection_id: String,
    /// Requested port, where zero selects a free port.
    pub port: u16,
    /// Response delay in milliseconds.
    pub delay_ms: u64,
    /// Whether this server is currently running.
    pub running: bool,
}

/// One request served by a mock server.
#[derive(Clone, Debug, PartialEq)]
pub struct MockHit {
    /// Unix timestamp in milliseconds.
    pub at: u128,
    /// HTTP method.
    pub method: String,
    /// URL path without query.
    pub path: String,
    /// Returned status code.
    pub status: u16,
    /// Name of the example or none for an unmatched request.
    pub example_name: Option<String>,
}

struct Running {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

/// Manages loopback-only mock servers and their bounded hit lists.
pub struct MockServers {
    collection: Arc<CollectionLoader>,
    hit: Arc<HitCallback>,
    running: Mutex<HashMap<String, Running>>,
    logs: Arc<Mutex<HashMap<String, Vec<MockHit>>>>,
}

impl MockServers {
    /// Creates a manager with a collection loader and hit event callback.
    pub fn new<C, H>(collection: C, hit: H) -> Self
    where
        C: Fn(&str) -> Result<Value, String> + Send + Sync + 'static,
        H: Fn(&str, MockHit) + Send + Sync + 'static,
    {
        Self {
            collection: Arc::new(collection),
            hit: Arc::new(hit),
            running: Mutex::new(HashMap::new()),
            logs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Starts a server on `127.0.0.1`, using port zero to select a free port.
    pub fn start(&self, mut mock: MockServer) -> Result<MockServer, String> {
        if mock.delay_ms > 3_600_000 {
            return Err("Invalid mock port or delay.".into());
        }
        let mut running = self
            .running
            .lock()
            .map_err(|_| "Mock server state is unavailable.")?;
        if running.contains_key(&mock.id) {
            return Err("Mock server is already running.".into());
        }
        let listener = TcpListener::bind(("127.0.0.1", mock.port))
            .map_err(|_| format!("Port {} could not be used.", mock.port))?;
        let address = listener
            .local_addr()
            .map_err(|_| "The mock server address could not be read.")?;
        listener
            .set_nonblocking(true)
            .map_err(|_| "The mock server could not start.")?;
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let collection = self.collection.clone();
        let hit = self.hit.clone();
        let id = mock.id.clone();
        let collection_id = mock.collection_id.clone();
        let worker_logs = self.logs.clone();
        let delay = mock.delay_ms;
        let thread = thread::Builder::new()
            .name(format!("http-mock-{}", mock.id))
            .spawn(move || {
                while !worker_stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            serve(
                                &mut stream,
                                &collection,
                                &collection_id,
                                &id,
                                delay,
                                &worker_logs,
                                &hit,
                            );
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10))
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|_| "The mock server could not start.")?;
        mock.port = address.port();
        mock.running = true;
        running.insert(mock.id.clone(), Running { stop, thread });
        Ok(mock)
    }
    /// Stops a running server and releases its port.
    pub fn stop(&self, id: &str) -> Result<(), String> {
        let server = self
            .running
            .lock()
            .map_err(|_| "Mock server state is unavailable.")?
            .remove(id);
        if let Some(server) = server {
            server.stop.store(true, Ordering::Relaxed);
            server
                .thread
                .join()
                .map_err(|_| "The mock server did not stop cleanly.")?;
        }
        Ok(())
    }
    /// Returns newest hits first, up to 200 entries.
    pub fn log(&self, id: &str) -> Vec<MockHit> {
        self.logs
            .lock()
            .ok()
            .and_then(|logs| logs.get(id).cloned())
            .unwrap_or_default()
    }
    /// Removes a server's in-memory hit list.
    pub fn forget(&self, id: &str) {
        if let Ok(mut logs) = self.logs.lock() {
            logs.remove(id);
        }
    }
    /// Reports whether a server is running.
    pub fn is_running(&self, id: &str) -> bool {
        self.running
            .lock()
            .is_ok_and(|servers| servers.contains_key(id))
    }
}

impl Drop for MockServers {
    fn drop(&mut self) {
        if let Ok(running) = self.running.get_mut() {
            for (_, server) in running.drain() {
                server.stop.store(true, Ordering::Relaxed);
                let _ = server.thread.join();
            }
        }
    }
}

fn serve(
    stream: &mut TcpStream,
    loader: &Arc<CollectionLoader>,
    collection_id: &str,
    id: &str,
    delay: u64,
    logs: &Arc<Mutex<HashMap<String, Vec<MockHit>>>>,
    hit: &Arc<HitCallback>,
) {
    // On Windows an accepted connection takes over the listener's non-blocking mode, and a request that arrives a moment
    // later would read as none.
    if stream.set_nonblocking(false).is_err() {
        return;
    }
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let Some((method, path, headers, body)) = read_request(stream) else {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    };
    let collection = loader(collection_id).unwrap_or(Value::Null);
    let matched = match_example(&collection, &method, &path, &headers, &body);
    if delay > 0 {
        thread::sleep(Duration::from_millis(delay));
    }
    let (status, name, response_body, response_headers) = if let Some(example) = matched {
        let status = example
            .get("status")
            .and_then(Value::as_u64)
            .filter(|value| (100..=599).contains(value))
            .and_then(|value| u16::try_from(value).ok())
            .unwrap_or(200);
        (
            status,
            example
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned),
            example
                .get("body")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            example
                .get("headers")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
        )
    } else {
        (
            404,
            None,
            format!(
                "No matching example. Available routes:\n{}",
                collection
                    .get("requests")
                    .and_then(Value::as_object)
                    .map(|requests| requests
                        .values()
                        .map(|r| format!(
                            "{} {}",
                            r.get("method").and_then(Value::as_str).unwrap_or("GET"),
                            request_path(r)
                        ))
                        .collect::<Vec<_>>()
                        .join("\n"))
                    .unwrap_or_default()
            ),
            Vec::new(),
        )
    };
    let mut response = format!(
        "HTTP/1.1 {status} {}\r\ncontent-length: {}\r\nconnection: close\r\n",
        if status == 404 { "Not Found" } else { "OK" },
        response_body.len()
    );
    if status == 404 {
        response.push_str("content-type: text/plain\r\n");
    }
    for header in response_headers {
        if header.get("enabled").and_then(Value::as_bool) != Some(false) {
            if let (Some(key), Some(value)) = (
                header.get("key").and_then(Value::as_str),
                header.get("value").and_then(Value::as_str),
            ) {
                if safe_header(key, value) {
                    response.push_str(&format!("{key}: {value}\r\n"));
                }
            }
        }
    }
    response.push_str("\r\n");
    response.push_str(&response_body);
    let logged_path = path.split('?').next().unwrap_or("/").to_owned();
    let entry = MockHit {
        at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_millis()),
        method,
        path: logged_path,
        status,
        example_name: name,
    };
    if let Ok(mut all) = logs.lock() {
        let list = all.entry(id.to_owned()).or_default();
        list.insert(0, entry.clone());
        list.truncate(LOG_LIMIT);
    }
    // Logged first, so whoever has the answer finds its hit in the list.
    let _ = stream.write_all(response.as_bytes());
    hit(id, entry);
}

fn read_request(
    stream: &mut TcpStream,
) -> Option<(String, String, HashMap<String, String>, String)> {
    let mut data = Vec::new();
    let mut chunk = [0; 4096];
    let mut head_end = None;
    loop {
        let count = stream.read(&mut chunk).ok()?;
        if count == 0 {
            return None;
        }
        data.extend_from_slice(&chunk[..count]);
        if data.len() > BODY_LIMIT + 32768 {
            return None;
        }
        if head_end.is_none() {
            head_end = data
                .windows(4)
                .position(|window| window == b"\r\n\r\n")
                .map(|index| index + 4);
        }
        if let Some(end) = head_end {
            let text = String::from_utf8_lossy(&data[..end]);
            let length = text
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .and_then(|value| value.trim().parse::<usize>().ok())
                })
                .unwrap_or(0)
                .min(BODY_LIMIT);
            if data.len() >= end + length {
                let mut lines = text.lines();
                let mut first = lines.next()?.split_whitespace();
                let method = first.next()?.to_owned();
                let target = first.next()?;
                let path = target.to_owned();
                let headers = lines
                    .filter_map(|line| {
                        line.split_once(':').map(|(key, value)| {
                            (key.trim().to_ascii_lowercase(), value.trim().to_owned())
                        })
                    })
                    .collect();
                let body = String::from_utf8_lossy(&data[end..end + length]).into_owned();
                return Some((method, path, headers, body));
            }
        }
    }
}

fn request_path(request: &Value) -> String {
    let raw = request.get("url").and_then(Value::as_str).unwrap_or("/");
    let mut normalized = String::new();
    let mut characters = raw.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '{' && characters.peek() == Some(&'{') {
            characters.next();
            let mut closed = false;
            while let Some(next) = characters.next() {
                if next == '}' && characters.peek() == Some(&'}') {
                    characters.next();
                    closed = true;
                    break;
                }
            }
            normalized.push_str(if closed { "placeholder" } else { "{{" });
        } else {
            normalized.push(character);
        }
    }
    url::Url::parse(&normalized)
        .map(|url| url.path().to_owned())
        .unwrap_or_else(|_| normalized.split('?').next().unwrap_or("/").to_owned())
}
fn match_example(
    collection: &Value,
    method: &str,
    target: &str,
    headers: &HashMap<String, String>,
    body: &str,
) -> Option<Value> {
    let (path, query_text) = target.split_once('?').unwrap_or((target, ""));
    let requests = collection.get("requests")?.as_object()?;
    for request in requests.values() {
        if request.get("method").and_then(Value::as_str)? != method {
            continue;
        }
        let expected = request_path(request);
        let a = expected.split('/').collect::<Vec<_>>();
        let b = path.split('/').collect::<Vec<_>>();
        if a.len() != b.len()
            || a.iter()
                .zip(&b)
                .any(|(left, right)| !left.starts_with(':') && left != right)
        {
            continue;
        }
        for example in request.get("examples").and_then(Value::as_array)? {
            let rule = example.get("match").unwrap_or(&Value::Null);
            if let Some(header) = rule
                .get("header")
                .filter(|rule| rule.get("enabled").and_then(Value::as_bool) == Some(true))
            {
                let key = header
                    .get("key")
                    .and_then(Value::as_str)?
                    .to_ascii_lowercase();
                if headers.get(&key).map(String::as_str)
                    != header.get("value").and_then(Value::as_str)
                {
                    continue;
                }
            }
            if let Some(query) = rule
                .get("query")
                .filter(|rule| rule.get("enabled").and_then(Value::as_bool) == Some(true))
            {
                let key = query.get("key").and_then(Value::as_str)?;
                let value = url::form_urlencoded::parse(query_text.as_bytes())
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value.into_owned());
                if value.as_deref() != query.get("value").and_then(Value::as_str) {
                    continue;
                }
            }
            if let Some(needle) = rule
                .get("bodyContains")
                .and_then(Value::as_str)
                .filter(|needle| !needle.is_empty())
            {
                if !body.contains(needle) {
                    continue;
                }
            }
            return Some(example.clone());
        }
    }
    None
}
fn safe_header(key: &str, value: &str) -> bool {
    !key.contains(['\r', '\n', ':']) && !value.contains(['\r', '\n'])
}
