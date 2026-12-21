//! Local protocol checks for origin refusal and per-request device authentication.

use dawsha_remote::{Device, DeviceRepository, RemoteAuth, RemoteServer, RemoteState};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Secrets(Mutex<BTreeMap<String, Vec<u8>>>);

impl dawsha_devtools::SecretStore for Secrets {
    fn save(&mut self, key: &str, algorithm: &str, value: &[u8]) -> Result<(), String> {
        if algorithm != "sha256" {
            return Err("Unsupported secret format.".into());
        }
        self.0
            .lock()
            .map_err(|_| "Secret storage is unavailable.".to_owned())?
            .insert(key.into(), value.into());
        Ok(())
    }
    fn load(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self
            .0
            .lock()
            .map_err(|_| "Secret storage is unavailable.".to_owned())?
            .get(key)
            .cloned())
    }
    fn delete(&mut self, key: &str) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "Secret storage is unavailable.".to_owned())?
            .remove(key);
        Ok(())
    }
}

#[derive(Default)]
struct Devices(Mutex<Vec<Device>>);

impl DeviceRepository for Devices {
    fn load(&self) -> Result<Vec<Device>, String> {
        Ok(self
            .0
            .lock()
            .map_err(|_| "Device storage is unavailable.".to_owned())?
            .clone())
    }
    fn save(&self, devices: &[Device]) -> Result<(), String> {
        *self
            .0
            .lock()
            .map_err(|_| "Device storage is unavailable.".to_owned())? = devices.to_vec();
        Ok(())
    }
}

struct EmptyState;
impl RemoteState for EmptyState {
    fn snapshot(&self, device_id: &str, device_name: &str, permissions: Value) -> Value {
        json!({"device":{"id":device_id,"name":device_name},"projects":[],"terminals":[],"permissions":permissions})
    }
    fn write_terminal(&self, _id: &str, _input: &str) -> Result<(), String> {
        Err("That terminal is no longer active.".into())
    }
    fn terminal_output(&self, _id: &str) -> Option<String> {
        None
    }
    fn stop_session(&self, _id: &str) -> bool {
        false
    }
}

fn auth() -> RemoteAuth {
    RemoteAuth::new(
        Box::new(Secrets::default()),
        Arc::new(Devices::default()),
        || 50_000,
    )
    .unwrap_or_else(|_| panic!("fake auth should initialize"))
}

fn request(address: SocketAddr, origin: &str) -> String {
    let mut stream =
        TcpStream::connect(address).unwrap_or_else(|_| panic!("server should accept loopback"));
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .unwrap_or_else(|_| panic!("timeout should be set"));
    write!(stream, "GET /dawsha/api/state HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: {}\r\nConnection: close\r\n\r\n", address.port(), origin).unwrap_or_else(|_| panic!("request should be written"));
    let mut reader = BufReader::new(stream);
    let mut status = String::new();
    reader
        .read_line(&mut status)
        .unwrap_or_else(|_| panic!("response status should be read"));
    status
}

fn raw_request(
    address: SocketAddr,
    method: &str,
    path: &str,
    origin: &str,
    cookie: &str,
    body: &str,
) -> String {
    let mut stream = TcpStream::connect(address)
        .unwrap_or_else(|_| panic!("loopback server should accept a connection"));
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .unwrap_or_else(|_| panic!("timeout should be set"));
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: {origin}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{}\r\n{body}", address.port(), body.len(), if cookie.is_empty() { String::new() } else { format!("Cookie: {cookie}\r\n") }).unwrap_or_else(|_| panic!("request should be written"));
    let mut response = String::new();
    BufReader::new(stream)
        .read_to_string(&mut response)
        .unwrap_or_else(|_| panic!("response should be read"));
    response
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_foreign_origins_and_requires_a_paired_device() {
    let server = RemoteServer::start(
        "127.0.0.1:0"
            .parse()
            .unwrap_or(SocketAddr::from(([127, 0, 0, 1], 0))),
        auth(),
        Arc::new(EmptyState),
        "launch-test",
        "https://phone.example",
    )
    .await
    .unwrap_or_else(|_| panic!("server should bind loopback"));
    let foreign = request(server.address, "https://other.example");
    assert!(foreign.starts_with("HTTP/1.1 403"));
    let unauthenticated = request(server.address, "https://phone.example");
    assert!(unauthenticated.starts_with("HTTP/1.1 401"));
}

#[tokio::test(flavor = "multi_thread")]
async fn serves_embedded_client_with_electron_cache_and_security_headers() {
    let server = RemoteServer::start(
        "127.0.0.1:0"
            .parse()
            .unwrap_or(SocketAddr::from(([127, 0, 0, 1], 0))),
        auth(),
        Arc::new(EmptyState),
        "unused",
        "https://phone.example",
    )
    .await
    .unwrap_or_else(|_| panic!("server should bind loopback"));
    let root = raw_request(server.address, "GET", "/", "https://phone.example", "", "");
    assert!(root.starts_with("HTTP/1.1 200"));
    assert!(root.contains("cache-control: no-store"));
    assert!(root.contains("content-security-policy:"));
    assert!(root.contains("Dawsha Remote"));
    let asset = raw_request(
        server.address,
        "GET",
        "/assets/remote-p7Zz5caD.js",
        "https://phone.example",
        "",
        "",
    );
    assert!(asset.starts_with("HTTP/1.1 200"));
    assert!(asset.contains("max-age=31536000, immutable"));
    assert!(asset.contains("text/javascript; charset=utf-8"));
}

#[tokio::test(flavor = "multi_thread")]
async fn real_client_pair_cookie_authorizes_state_without_launch_header() {
    let auth = auth();
    let pairing = auth
        .create_pairing_code()
        .unwrap_or_else(|_| panic!("pairing code should be created"));
    let server = RemoteServer::start(
        "127.0.0.1:0"
            .parse()
            .unwrap_or(SocketAddr::from(([127, 0, 0, 1], 0))),
        auth,
        Arc::new(EmptyState),
        "unused",
        "https://phone.example",
    )
    .await
    .unwrap_or_else(|_| panic!("server should bind loopback"));
    let paired = raw_request(
        server.address,
        "POST",
        "/dawsha/api/pair",
        "https://phone.example",
        "",
        &format!("{{\"code\":\"{}\",\"deviceName\":\"Phone\"}}", pairing.code),
    );
    assert!(paired.starts_with("HTTP/1.1 200"));
    let cookie_line = paired
        .lines()
        .find(|line| line.to_ascii_lowercase().starts_with("set-cookie:"))
        .unwrap_or_else(|| panic!("pair response should set a cookie"));
    let cookie = cookie_line
        .trim_start_matches("set-cookie:")
        .trim()
        .split(';')
        .next()
        .unwrap_or_default();
    let state = raw_request(
        server.address,
        "GET",
        "/dawsha/api/state",
        "https://phone.example",
        cookie,
        "",
    );
    assert!(state.starts_with("HTTP/1.1 200"));
    assert!(state.contains("\"name\":\"Phone\""));
}
