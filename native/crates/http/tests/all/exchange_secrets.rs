//! What a send must never do: reach another host with credentials, or show them again.

use dawsha_http::{run_exchange, Exchange};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

fn read_head(stream: &mut TcpStream) -> String {
    let mut buffer = [0_u8; 4096];
    let size = stream.read(&mut buffer).unwrap_or(0);
    String::from_utf8_lossy(&buffer[..size]).into_owned()
}

fn serve(listener: TcpListener, reply: String) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let head = read_head(&mut stream);
        stream.write_all(reply.as_bytes()).expect("reply");
        head
    })
}

#[test]
fn variables_are_filled_and_secrets_neither_follow_redirects_nor_show() {
    let first = TcpListener::bind("127.0.0.1:0").expect("bind");
    let second = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", first.local_addr().expect("address"));
    let other = format!("http://{}", second.local_addr().expect("address"));
    let one = serve(
        first,
        format!("HTTP/1.1 302 Found\r\nLocation: {other}/next\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
    );
    let two = serve(
        second,
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 12\r\nConnection: close\r\n\r\ns3cr3t-value".to_owned(),
    );
    let mut workspace = json!({
        "globals":[{"key":"key","currentValue":"s3cr3t-value","type":"secret","enabled":true}],
        "environments":[{"id":"e","variables":[{"key":"baseUrl","currentValue":base,"enabled":true}]}],
        "collections":[]
    });
    let request = json!({"id":"r","method":"GET","url":"{{baseUrl}}/users/:id","pathVariables":[{"key":"id","value":"a b","enabled":true}],
        "headers":[{"key":"X-Api-Key","value":"{{key}}","enabled":true}],"auth":{"type":"bearer","token":"{{key}}"},"body":{"type":"none"}});
    let done = run_exchange(
        &Exchange {
            request: &request,
            collection_id: None,
            environment_id: Some("e"),
            variables: &Default::default(),
            scripts: false,
            body_cap_bytes: 1024,
            project_dir: None,
            cancelled: None,
        },
        &mut workspace,
        &mut Vec::new(),
    );
    let first_head = one.join().expect("first server").to_ascii_lowercase();
    let second_head = two.join().expect("second server").to_ascii_lowercase();
    assert!(first_head.starts_with("get /users/a%20b "));
    assert!(first_head.contains("authorization: bearer s3cr3t-value"));
    assert!(!second_head.contains("s3cr3t-value"));
    let response: Value = done.response.expect("response");
    assert!(!response.to_string().contains("s3cr3t-value"));
    assert!(!done.request.to_string().contains("s3cr3t-value"));
}
