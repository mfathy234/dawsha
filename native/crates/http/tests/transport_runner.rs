use dawsha_http::{parse_data, run_collection_controlled, RunContext, RunProgress, RunnerOptions};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;

#[test]
fn parses_csv_and_json_rows_with_unicode_and_rejects_bad_csv() {
    let csv = parse_data("name,city\n\"أحمد\",Cairo\n", false).expect("valid CSV");
    assert_eq!(csv[0]["name"], "أحمد");
    let json = parse_data(r#"[{"count":2,"name":"علي"}]"#, true).expect("valid JSON");
    assert_eq!(json[0]["count"], "2");
    assert!(parse_data("a,a\n1,2", false).is_err());
    assert!(parse_data("name\n\"unfinished", false).is_err());
}

#[test]
fn controlled_runner_uses_temp_data_and_reports_completion() {
    let root = std::env::temp_dir().join(format!("dawsha-http-runner-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder");
    let data_path = root.join("rows.csv");
    std::fs::write(&data_path, "name\nأحمد\n").expect("data file");
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    let address = listener.local_addr().expect("listener address");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("request accepted");
        let mut request = [0u8; 2048];
        let count = stream.read(&mut request).expect("request read");
        assert!(String::from_utf8_lossy(&request[..count]).contains("%D8"));
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .expect("response written");
    });
    let collection = serde_json::json!({"order":["r"],"folders":{},"requests":{"r":{"id":"r","name":"Arabic","method":"GET","url":format!("http://{address}/{{{{name}}}}"),"headers":[],"params":[],"body":{"type":"none"},"auth":{"type":"none"},"settings":{"timeoutMs":2000}}}});
    let cancelled = AtomicBool::new(false);
    let mut events: Vec<RunProgress> = Vec::new();
    let options = RunnerOptions {
        iterations: 1,
        data_file: Some(data_path),
        ..RunnerOptions::default()
    };
    let result = run_collection_controlled(
        RunContext {
            collection: &collection,
            folder_id: None,
            request_ids: None,
            options: &options,
            body_cap_bytes: 1024,
            project_dir: None,
            cancelled: &cancelled,
        },
        |event| events.push(event),
    )
    .expect("runner completes");
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].status, Some(200));
    assert!(events
        .last()
        .is_some_and(|event| event.done && event.completed == 1));
    server.join().expect("server thread");
    std::fs::remove_dir_all(root).expect("remove temp folder");
}

#[test]
fn missing_runner_data_is_a_readable_error() {
    let collection = serde_json::json!({"order":[],"folders":{},"requests":{}});
    let options = RunnerOptions {
        iterations: 1,
        data_file: Some(
            std::env::temp_dir().join(format!("dawsha-http-no-file-{}.json", std::process::id())),
        ),
        ..RunnerOptions::default()
    };
    assert!(run_collection_controlled(
        RunContext {
            collection: &collection,
            folder_id: None,
            request_ids: None,
            options: &options,
            body_cap_bytes: 1024,
            project_dir: None,
            cancelled: &AtomicBool::new(false)
        },
        |_| {}
    )
    .is_err());
}

#[test]
fn runner_stops_all_iterations_after_a_failed_status() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    let address = listener.local_addr().expect("listener address");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("only first request expected");
        let mut request = [0u8; 1024];
        let _ = stream.read(&mut request);
        stream
            .write_all(b"HTTP/1.1 500 Failed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .expect("failed response written");
    });
    let collection = serde_json::json!({"order":["r"],"folders":{},"requests":{"r":{"id":"r","name":"Fail","method":"GET","url":format!("http://{address}/"),"headers":[],"params":[],"body":{"type":"none"},"auth":{"type":"none"},"settings":{"timeoutMs":2000}}}});
    let options = RunnerOptions {
        iterations: 3,
        stop_on_failure: true,
        ..RunnerOptions::default()
    };
    let steps = run_collection_controlled(
        RunContext {
            collection: &collection,
            folder_id: None,
            request_ids: None,
            options: &options,
            body_cap_bytes: 1024,
            project_dir: None,
            cancelled: &AtomicBool::new(false),
        },
        |_| {},
    )
    .expect("runner completes");
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].status, Some(500));
    server.join().expect("server thread");
}
