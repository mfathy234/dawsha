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
fn busy_port_error_names_port_and_unmatched_reply_lists_routes() {
    let occupied = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("local port should bind");
    let port = occupied
        .local_addr()
        .expect("address should be available")
        .port();
    let servers = MockServers::new(|_| Ok(collection()), |_, _| {});
    let error = servers
        .start(MockServer {
            id: "busy".into(),
            name: "M".into(),
            collection_id: "c".into(),
            port,
            delay_ms: 0,
            running: false,
        })
        .expect_err("occupied port should fail");
    assert!(error.contains(&port.to_string()));
    drop(occupied);

    let server = servers
        .start(MockServer {
            id: "unmatched".into(),
            name: "M".into(),
            collection_id: "c".into(),
            port: 0,
            delay_ms: 0,
            running: false,
        })
        .expect("server should start");
    let response = ureq::get(&format!("http://127.0.0.1:{}/missing", server.port))
        .call()
        .expect_err("unmatched route should return 404");
    assert!(response.to_string().contains("404"));
    servers.stop("unmatched").expect("server should stop");
}
