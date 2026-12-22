//! Local protocol checks for origin refusal and per-request device authentication.

use dawsha_remote::{
    Capabilities, Device, DeviceRepository, RemoteAuth, RemoteServer, RemoteState,
};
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

struct ReadyState;
impl RemoteState for ReadyState {
    fn snapshot(&self, device_id: &str, device_name: &str, permissions: Value) -> Value {
        json!({"device":{"id":device_id,"name":device_name},"projects":[],"terminals":[],"permissions":permissions})
    }
    fn write_terminal(&self, _id: &str, _input: &str) -> Result<(), String> {
        Ok(())
    }
    fn terminal_output(&self, _id: &str) -> Option<String> {
        Some("output".into())
    }
    fn stop_session(&self, _id: &str) -> bool {
        true
    }
    fn list_sessions(&self) -> Result<Value, String> {
        Ok(json!({"projects":[]}))
    }
    fn start_session(&self, _request: Value) -> Result<Value, String> {
        Ok(json!({"id":"s-0000000000000001"}))
    }
    fn resize_terminal(&self, _id: &str, _cols: u16, _rows: u16) -> Result<(), String> {
        Ok(())
    }
    fn read_chat(&self, _id: &str, _version: Option<&str>) -> Result<Value, String> {
        Ok(json!({"status":"ok"}))
    }
    fn send_chat(&self, _id: &str, _text: &str) -> Result<Value, String> {
        Ok(json!({"ok":true}))
    }
    fn list_approvals(&self) -> Result<Value, String> {
        Ok(json!({"items":[
            {"id":"command","kind":"command","summary":"cargo test"},
            {"id":"answer","kind":"other","summary":"A question"}
        ],"history":[],"notify":false}))
    }
    fn approval_permission(&self, _id: &str) -> Result<String, String> {
        Ok("commands".into())
    }
    fn answer_approval(&self, _request: Value) -> Result<Value, String> {
        Ok(json!({"ok":true}))
    }
}

fn paired(auth: &RemoteAuth) -> String {
    let code = auth
        .create_pairing_code()
        .unwrap_or_else(|_| panic!("pair code should be created"));
    let device = auth
        .pair(&code.code, "Phone")
        .unwrap_or_else(|_| panic!("phone should pair"));
    format!("dawsha_remote={}", device.token)
}

async fn test_server(auth: RemoteAuth, state: Arc<dyn RemoteState>) -> RemoteServer {
    RemoteServer::start(
        "127.0.0.1:0"
            .parse()
            .unwrap_or(SocketAddr::from(([127, 0, 0, 1], 0))),
        auth,
        state,
        "unused",
        "https://phone.example",
    )
    .await
    .unwrap_or_else(|_| panic!("server should bind loopback"))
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

#[tokio::test(flavor = "multi_thread")]
async fn control_routes_refuse_default_permissions_and_allow_enabled_permissions() {
    let auth = auth();
    let cookie = paired(&auth);
    let server = test_server(auth.clone(), Arc::new(ReadyState)).await;
    let denied = [
        (
            "POST",
            "/dawsha/api/terminal/input",
            "{\"id\":\"s-0000000000000001\",\"data\":\"hello\"}",
        ),
        (
            "POST",
            "/dawsha/api/terminal/resize",
            "{\"id\":\"s-0000000000000001\",\"cols\":80,\"rows\":24}",
        ),
        ("POST", "/dawsha/api/session", "{}"),
        (
            "POST",
            "/dawsha/api/session/stop",
            "{\"id\":\"s-0000000000000001\"}",
        ),
        (
            "POST",
            "/dawsha/api/chat/send",
            "{\"id\":\"s-0000000000000001\",\"text\":\"hello\"}",
        ),
        ("GET", "/dawsha/api/approvals", ""),
        (
            "POST",
            "/dawsha/api/approvals/answer",
            "{\"id\":\"s-0000000000000001\",\"fingerprint\":\"0000000000000000\",\"allow\":false}",
        ),
    ];
    for (method, path, body) in denied {
        let response = raw_request(
            server.address,
            method,
            path,
            "https://phone.example",
            &cookie,
            body,
        );
        assert!(
            response.starts_with("HTTP/1.1 403"),
            "{method} {path} must be refused without permission"
        );
    }

    auth.set_capabilities(Capabilities {
        commands: false,
        answers: true,
        messages: true,
        sessions: true,
        full_output: true,
    })
    .unwrap_or_else(|_| panic!("permissions should update"));
    let command_approval = raw_request(
        server.address,
        "POST",
        "/dawsha/api/approvals/answer",
        "https://phone.example",
        &cookie,
        "{\"id\":\"s-0000000000000001\",\"fingerprint\":\"0000000000000000\",\"allow\":false}",
    );
    assert!(command_approval.starts_with("HTTP/1.1 403"));
    auth.set_capabilities(Capabilities {
        commands: true,
        answers: true,
        messages: true,
        sessions: true,
        full_output: true,
    })
    .unwrap_or_else(|_| panic!("permissions should update"));
    for (method, path, body) in denied {
        let response = raw_request(
            server.address,
            method,
            path,
            "https://phone.example",
            &cookie,
            body,
        );
        assert!(
            response.starts_with("HTTP/1.1 200"),
            "{method} {path} must reach the host when permitted"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn terminal_input_above_the_character_limit_is_rejected() {
    let auth = auth();
    let cookie = paired(&auth);
    auth.set_capabilities(Capabilities {
        commands: false,
        answers: false,
        messages: true,
        sessions: false,
        full_output: false,
    })
    .unwrap_or_else(|_| panic!("permissions should update"));
    let server = test_server(auth, Arc::new(ReadyState)).await;
    let body = serde_json::json!({
        "id":"s-0000000000000001",
        "data":"x".repeat(4097)
    })
    .to_string();
    let response = raw_request(
        server.address,
        "POST",
        "/dawsha/api/terminal/input",
        "https://phone.example",
        &cookie,
        &body,
    );
    assert!(response.starts_with("HTTP/1.1 400"));
}

#[tokio::test(flavor = "multi_thread")]
async fn logout_revokes_the_device_token() {
    let auth = auth();
    let cookie = paired(&auth);
    let token = cookie
        .strip_prefix("dawsha_remote=")
        .unwrap_or_default()
        .to_owned();
    let server = test_server(auth.clone(), Arc::new(ReadyState)).await;
    let response = raw_request(
        server.address,
        "POST",
        "/dawsha/api/logout",
        "https://phone.example",
        &cookie,
        "",
    );
    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(auth.authorize(&token).is_none());
    assert!(response.contains("Max-Age=0"));
}

#[tokio::test(flavor = "multi_thread")]
async fn revoking_a_device_closes_its_open_terminal_socket() {
    let auth = auth();
    let cookie = paired(&auth);
    auth.set_capabilities(Capabilities {
        commands: true,
        answers: true,
        messages: true,
        sessions: true,
        full_output: true,
    })
    .unwrap_or_else(|_| panic!("permissions should update"));
    let token = cookie
        .strip_prefix("dawsha_remote=")
        .unwrap_or_default()
        .to_owned();
    let device = auth
        .authorize(&token)
        .unwrap_or_else(|| panic!("paired token should be authorized"));
    let server = test_server(auth.clone(), Arc::new(ReadyState)).await;
    let mut stream = TcpStream::connect(server.address)
        .unwrap_or_else(|_| panic!("loopback server should accept the socket"));
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .unwrap_or_else(|_| panic!("socket timeout should be set"));
    write!(
        stream,
        "GET /dawsha/api/terminal/output HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: https://phone.example\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nCookie: {cookie}\r\n\r\n",
        server.address.port()
    )
    .unwrap_or_else(|_| panic!("websocket handshake should be written"));
    let mut reader = BufReader::new(stream);
    let mut status = String::new();
    reader
        .read_line(&mut status)
        .unwrap_or_else(|_| panic!("websocket handshake response should arrive"));
    assert!(status.starts_with("HTTP/1.1 101"));
    loop {
        let mut header = String::new();
        reader
            .read_line(&mut header)
            .unwrap_or_else(|_| panic!("websocket handshake headers should arrive"));
        if header == "\r\n" {
            break;
        }
    }
    auth.revoke(&device.id);
    let mut frame = [0_u8; 2];
    reader
        .get_mut()
        .read_exact(&mut frame)
        .unwrap_or_else(|_| panic!("revoked socket should close promptly"));
    assert_eq!(frame[0], 0x88, "server sends a WebSocket close frame");
}

#[tokio::test(flavor = "multi_thread")]
async fn approval_list_hides_prompt_kinds_without_the_matching_permission() {
    let auth = auth();
    let cookie = paired(&auth);
    auth.set_capabilities(Capabilities {
        commands: true,
        answers: false,
        messages: false,
        sessions: false,
        full_output: false,
    })
    .unwrap_or_else(|_| panic!("permissions should update"));
    let server = test_server(auth, Arc::new(ReadyState)).await;
    let response = raw_request(
        server.address,
        "GET",
        "/dawsha/api/approvals",
        "https://phone.example",
        &cookie,
        "",
    );
    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(response.contains("cargo test"));
    assert!(!response.contains("A question"));
}

#[tokio::test(flavor = "multi_thread")]
async fn reports_when_the_loopback_port_is_already_in_use() {
    let occupied = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .unwrap_or_else(|_| panic!("test port should bind"));
    let address = occupied
        .local_addr()
        .unwrap_or_else(|_| panic!("test port should be available"));
    let result = RemoteServer::start(
        address,
        auth(),
        Arc::new(EmptyState),
        "",
        "https://phone.example",
    )
    .await;
    assert_eq!(
        result.err(),
        Some("The remote access port is already in use. Close the other server or choose another port.".into())
    );
}
