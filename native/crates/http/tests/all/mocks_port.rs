use dawsha_http::{MockServer, MockServers};
use serde_json::json;
use std::sync::{Arc, Mutex};

fn collection() -> serde_json::Value {
    json!({"id":"c","requests":{"r":{"id":"r","method":"POST","url":"http://example.test/users/:id","examples":[{"id":"e","name":"Arabic مثال","status":201,"body":"ok","headers":[],"match":{"header":{"key":"x-test","value":"needle","enabled":true},"query":{"key":"view","value":"full","enabled":true},"bodyContains":"needle"}}]}}})
}

#[test]
fn serves_matching_example_and_records_hit_then_stop_releases_port() {
    let hits = Arc::new(Mutex::new(Vec::new()));
    let sink = hits.clone();
    let servers = MockServers::new(
        |_| Ok(collection()),
        move |_, hit| {
            if let Ok(mut list) = sink.lock() {
                list.push(hit);
            }
        },
    );
    let started = servers
        .start(MockServer {
            id: "m".into(),
            name: "M".into(),
            collection_id: "c".into(),
            port: 0,
            delay_ms: 0,
            running: false,
        })
        .expect("server should start");
    let response = ureq::post(&format!(
        "http://127.0.0.1:{}/users/42?view=full",
        started.port
    ))
    .set("x-test", "needle")
    .send_string("needle")
    .expect("request should return a response");
    assert_eq!(response.status(), 201);
    assert_eq!(
        servers.log("m")[0].example_name.as_deref(),
        Some("Arabic مثال")
    );
    servers.stop("m").expect("server should stop");
    assert!(!servers.is_running("m"));
}

#[test]
fn a_request_that_arrives_after_the_connection_is_answered() {
    use std::io::{Read, Write};
    let servers = MockServers::new(|_| Ok(collection()), |_, _| {});
    let started = servers
        .start(MockServer {
            id: "late".into(),
            name: "Late".into(),
            collection_id: "c".into(),
            port: 0,
            delay_ms: 0,
            running: false,
        })
        .expect("server should start");
    let mut stream =
        std::net::TcpStream::connect(("127.0.0.1", started.port)).expect("a connection");
    std::thread::sleep(std::time::Duration::from_millis(150));
    stream
        .write_all(b"GET /nothing HTTP/1.1\r\nhost: localhost\r\n\r\n")
        .expect("a request");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("an answer");
    assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
}
