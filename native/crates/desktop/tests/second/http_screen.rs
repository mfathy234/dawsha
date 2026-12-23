//! Covers HTTP screen routing and its local transport integration.

use serde_json::json;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

#[test]
fn http_layout_routes_and_sends_to_a_local_listener() {
    assert_eq!(
        dawsha_desktop::app::Layout::from_name("HTTP"),
        Some(dawsha_desktop::app::Layout::Http)
    );

    let base = std::env::temp_dir().join(format!("dawsha-http-screen-{}", std::process::id()));
    let root = base.join("project");
    std::fs::create_dir_all(&root).expect("create temporary project folder");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local listener");
    let address = listener.local_addr().expect("read local listener address");
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept local request");
        let mut request = [0_u8; 512];
        let _ = stream.read(&mut request).expect("read local request");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .expect("write local response");
    });
    let response = dawsha_http::send_http(
        &json!({"method":"GET","url":format!("http://{address}/health"),"headers":[],"params":[],"auth":{"type":"none"},"body":{"type":"none"}}),
        1024,
        root.to_str(),
    )
    .expect("send to local listener");
    server.join().expect("join local server");
    assert_eq!(
        response.get("status").and_then(serde_json::Value::as_u64),
        Some(200)
    );
}
