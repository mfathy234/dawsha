mod common;

use common::{spec, Answer, FakeLauncher, Respond};
use dawsha_lsp::host::{Host, HostEvent, HostOptions, TempDoc};
use dawsha_lsp::launch::Launcher;
use dawsha_lsp::types::{ContentChange, Language, Position, Range, ServerState};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

type Log = Arc<Mutex<Vec<(String, Value)>>>;

fn options() -> HostOptions {
    HostOptions {
        idle: Duration::from_secs(600),
        max_per_language: 2,
        request: Duration::from_secs(5),
        start: Duration::from_secs(5),
        stop: Duration::from_millis(200),
    }
}

fn events() -> (
    Arc<dyn Fn(HostEvent) + Send + Sync>,
    mpsc::Receiver<HostEvent>,
) {
    let (sender, receiver) = mpsc::channel();
    let sender = Mutex::new(sender);
    (
        Arc::new(move |event| {
            if let Ok(tx) = sender.lock() {
                let _ = tx.send(event);
            }
        }),
        receiver,
    )
}

fn wait_for(
    receiver: &mpsc::Receiver<HostEvent>,
    matches: impl Fn(&HostEvent) -> bool,
) -> HostEvent {
    loop {
        let event = receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("an event in time");
        if matches(&event) {
            return event;
        }
    }
}

fn state_event(key: String, state: ServerState) -> impl Fn(&HostEvent) -> bool {
    move |event| matches!(event, HostEvent::State { key: k, state: s, .. } if *k == key && *s == state)
}

fn recording(log: Log, diagnostics: Option<Value>) -> Respond {
    Arc::new(move |method, params, send| {
        log.lock()
            .expect("log")
            .push((method.to_string(), params.clone()));
        match method {
            "initialize" => Answer::Result(json!({ "capabilities": { "textDocumentSync": 2 } })),
            "shutdown" => Answer::Result(Value::Null),
            "textDocument/didOpen" => {
                if let Some(found) = &diagnostics {
                    send(
                        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": params["textDocument"]["uri"], "diagnostics": found } }),
                    );
                }
                Answer::Silent
            }
            "textDocument/hover" => Answer::Result(
                json!({ "contents": { "kind": "markdown", "value": "```ts\nlet a: number\n```\nA number." } }),
            ),
            "boom" => Answer::Exit,
            _ => Answer::Silent,
        }
    })
}

fn position() -> Value {
    json!({ "line": 0, "character": 4 })
}

fn logged(log: &Log, method: &str) -> Value {
    for _ in 0..500 {
        if let Some((_, params)) = log
            .lock()
            .expect("log")
            .iter()
            .find(|(name, _)| name == method)
        {
            return params.clone();
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("{method} was not sent");
}

fn sent(log: &Log) -> Vec<String> {
    log.lock()
        .expect("log")
        .iter()
        .map(|(method, _)| method.clone())
        .collect()
}

fn server_for(root: &Path) -> dawsha_lsp::spec::ServerSpec {
    spec(
        &format!("typescript:{}", root.display()),
        Language::TypeScript,
        root,
    )
}

fn host_with(
    respond: Respond,
    options: HostOptions,
) -> (Host, mpsc::Receiver<HostEvent>, Arc<FakeLauncher>) {
    let launcher = Arc::new(FakeLauncher::new(respond));
    let (emit, receiver) = events();
    let shared: Arc<dyn Launcher> = Arc::clone(&launcher) as Arc<dyn Launcher>;
    (Host::new(options, shared, emit), receiver, launcher)
}

#[test]
fn opening_a_document_starts_the_server_and_its_diagnostics_arrive() {
    let root = PathBuf::from("/work/app");
    let log: Log = Arc::default();
    let diagnostics = json!([{ "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } }, "severity": 1, "message": "bad" }]);
    let (host, receiver, _) = host_with(recording(Arc::clone(&log), Some(diagnostics)), options());
    let server = server_for(&root);
    host.open(
        &server,
        "file:///work/app/a.ts",
        "typescript",
        1,
        "let a".to_string(),
    );
    wait_for(
        &receiver,
        state_event(server.id.clone(), ServerState::Ready),
    );
    let found = wait_for(&receiver, |event| {
        matches!(event, HostEvent::Diagnostics { .. })
    });
    assert!(
        matches!(found, HostEvent::Diagnostics { ref uri, ref diagnostics, .. } if uri == "file:///work/app/a.ts" && diagnostics.len() == 1)
    );
    assert_eq!(host.live_servers(), vec![server.id.clone()]);
    let methods = sent(&log);
    assert!(methods.contains(&"initialize".to_string()));
    assert!(methods.contains(&"initialized".to_string()));
    assert!(methods.contains(&"textDocument/didOpen".to_string()));
    host.shutdown();
}

#[test]
fn a_request_returns_the_hover_text_for_the_document() {
    let root = PathBuf::from("/work/app");
    let log: Log = Arc::default();
    let (host, _receiver, _) = host_with(recording(Arc::clone(&log), None), options());
    let server = server_for(&root);
    host.open(
        &server,
        "file:///work/app/a.ts",
        "typescript",
        1,
        "let a".to_string(),
    );
    let outcome = host
        .request(
            1,
            &server,
            "textDocument/hover",
            json!({ "position": position() }),
            None,
            None,
        )
        .expect("answer");
    assert!(!outcome.truncated);
    assert_eq!(outcome.result["contents"]["kind"], json!("markdown"));
    let request = logged(&log, "textDocument/hover");
    assert_eq!(request["position"], position());
    host.shutdown();
}

#[test]
fn a_temporary_document_is_opened_for_one_request_and_closed_after() {
    let root = PathBuf::from("/work/app");
    let log: Log = Arc::default();
    let (host, _receiver, _) = host_with(recording(Arc::clone(&log), None), options());
    let server = server_for(&root);
    let temp = TempDoc {
        uri: "file:///work/app/b.ts".to_string(),
        language_id: "typescript".to_string(),
        text: "let b".to_string(),
    };
    host.request(
        1,
        &server,
        "textDocument/hover",
        json!({ "position": position() }),
        None,
        Some(temp),
    )
    .expect("answer");
    let methods = sent(&log);
    let open = methods
        .iter()
        .position(|method| method == "textDocument/didOpen")
        .expect("opened");
    let hover = methods
        .iter()
        .position(|method| method == "textDocument/hover")
        .expect("hover");
    logged(&log, "textDocument/didClose");
    let methods = sent(&log);
    let close = methods
        .iter()
        .position(|method| method == "textDocument/didClose")
        .expect("closed");
    assert!(open < hover && hover < close);
    host.shutdown();
}

#[test]
fn a_request_past_its_timeout_is_cancelled() {
    let root = PathBuf::from("/work/app");
    let (host, _receiver, _) = host_with(recording(Arc::default(), None), options());
    let server = server_for(&root);
    host.open(
        &server,
        "file:///work/app/a.ts",
        "typescript",
        1,
        "x".to_string(),
    );
    let failure = host
        .request(
            2,
            &server,
            "slow",
            json!({}),
            Some(Duration::from_millis(100)),
            None,
        )
        .expect_err("timed out");
    assert!(failure.cancelled);
    assert_eq!(failure.message, "The request was cancelled.");
    host.shutdown();
}

#[test]
fn cancelling_from_another_thread_ends_a_waiting_request() {
    let root = PathBuf::from("/work/app");
    let (host, _receiver, _) = host_with(recording(Arc::default(), None), options());
    let host = Arc::new(host);
    let server = server_for(&root);
    host.open(
        &server,
        "file:///work/app/a.ts",
        "typescript",
        1,
        "x".to_string(),
    );
    let canceller = Arc::clone(&host);
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        canceller.cancel(9);
    });
    let failure = host
        .request(9, &server, "slow", json!({}), None, None)
        .expect_err("cancelled");
    assert!(failure.cancelled);
    host.shutdown();
}

#[test]
fn a_change_reaches_a_server_that_takes_incremental_sync() {
    let root = PathBuf::from("/work/app");
    let log: Log = Arc::default();
    let (host, receiver, _) = host_with(recording(Arc::clone(&log), None), options());
    let server = server_for(&root);
    host.open(
        &server,
        "file:///work/app/a.ts",
        "typescript",
        1,
        "let a".to_string(),
    );
    wait_for(
        &receiver,
        state_event(server.id.clone(), ServerState::Ready),
    );
    let change = ContentChange {
        range: Some(Range {
            start: Position {
                line: 0,
                character: 4,
            },
            end: Position {
                line: 0,
                character: 5,
            },
        }),
        text: "b".to_string(),
    };
    host.change(&server.id, "file:///work/app/a.ts", 2, &[change])
        .expect("change");
    let params = logged(&log, "textDocument/didChange");
    assert_eq!(params["textDocument"]["version"], json!(2));
    assert_eq!(params["contentChanges"][0]["text"], json!("b"));
    assert!(host
        .change("typescript:/none", "file:///x.ts", 1, &[])
        .is_err());
    host.shutdown();
}

#[test]
fn a_server_with_a_project_load_shows_loading_until_its_progress_ends() {
    let root = PathBuf::from("/work/app");
    let respond: Respond = Arc::new(|method, _params, send| match method {
        "initialize" => Answer::Result(json!({ "capabilities": {} })),
        "initialized" => {
            send(
                json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "load", "value": { "kind": "begin", "title": "Loading", "message": "projects" } } }),
            );
            send(
                json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "load", "value": { "kind": "end" } } }),
            );
            Answer::Silent
        }
        "shutdown" => Answer::Result(Value::Null),
        _ => Answer::Silent,
    });
    let (host, receiver, _) = host_with(respond, options());
    let mut server = server_for(&root);
    server.reports_load = true;
    host.open(
        &server,
        "file:///work/app/a.ts",
        "typescript",
        1,
        "x".to_string(),
    );
    let loading = wait_for(&receiver, |event| {
        matches!(
            event,
            HostEvent::State {
                state: ServerState::Loading,
                ..
            }
        )
    });
    assert!(
        matches!(loading, HostEvent::State { message: Some(ref text), .. } if !text.is_empty())
    );
    wait_for(
        &receiver,
        state_event(server.id.clone(), ServerState::Ready),
    );
    host.shutdown();
}

#[test]
fn a_server_that_stops_is_reported_and_starts_again_on_the_next_request() {
    let root = PathBuf::from("/work/app");
    let (host, receiver, launcher) = host_with(recording(Arc::default(), None), options());
    let server = server_for(&root);
    host.open(
        &server,
        "file:///work/app/a.ts",
        "typescript",
        1,
        "x".to_string(),
    );
    wait_for(
        &receiver,
        state_event(server.id.clone(), ServerState::Ready),
    );
    let failure = host
        .request(3, &server, "boom", json!({}), None, None)
        .expect_err("server exited");
    assert!(!failure.message.is_empty());
    let stopped = wait_for(
        &receiver,
        state_event(server.id.clone(), ServerState::Stopped),
    );
    assert!(
        matches!(stopped, HostEvent::State { message: Some(ref text), .. } if text.starts_with("The language server stopped."))
    );
    host.request(
        4,
        &server,
        "textDocument/hover",
        json!({ "position": position() }),
        None,
        None,
    )
    .expect("restarted");
    assert_eq!(launcher.launches.load(Ordering::SeqCst), 2);
    host.shutdown();
}

#[test]
fn a_failed_launch_is_an_error_state_with_its_reason() {
    let root = PathBuf::from("/work/app");
    let mut launcher = FakeLauncher::new(recording(Arc::default(), None));
    launcher.fail = Some("The server binary is missing.".to_string());
    let (emit, receiver) = events();
    let host = Host::new(options(), Arc::new(launcher), emit);
    let server = server_for(&root);
    host.open(
        &server,
        "file:///work/app/a.ts",
        "typescript",
        1,
        "x".to_string(),
    );
    let error = wait_for(
        &receiver,
        state_event(server.id.clone(), ServerState::Error),
    );
    assert!(
        matches!(error, HostEvent::State { message: Some(ref text), .. } if text == "The server binary is missing.")
    );
    assert_eq!(host.state(&server.id), Some(ServerState::Error));
}

#[test]
fn starting_a_second_server_of_a_language_stops_the_least_recently_used_one() {
    let first_root = PathBuf::from("/work/first");
    let second_root = PathBuf::from("/work/second");
    let limited = HostOptions {
        max_per_language: 1,
        ..options()
    };
    let (host, receiver, _) = host_with(recording(Arc::default(), None), limited);
    let first = server_for(&first_root);
    let second = server_for(&second_root);
    host.open(
        &first,
        "file:///work/first/a.ts",
        "typescript",
        1,
        "x".to_string(),
    );
    wait_for(&receiver, state_event(first.id.clone(), ServerState::Ready));
    host.open(
        &second,
        "file:///work/second/a.ts",
        "typescript",
        1,
        "y".to_string(),
    );
    let evicted = wait_for(
        &receiver,
        |event| matches!(event, HostEvent::State { key, state: ServerState::Stopped, message: Some(text) } if *key == first.id && text.contains("free memory")),
    );
    assert!(matches!(evicted, HostEvent::State { .. }));
    host.shutdown();
}

#[test]
fn restart_keeps_open_documents_and_stop_forgets_the_server() {
    let root = PathBuf::from("/work/app");
    let (host, receiver, launcher) = host_with(recording(Arc::default(), None), options());
    let server = server_for(&root);
    host.open(
        &server,
        "file:///work/app/a.ts",
        "typescript",
        1,
        "x".to_string(),
    );
    wait_for(
        &receiver,
        state_event(server.id.clone(), ServerState::Ready),
    );
    host.restart(&server.id, None);
    wait_for(
        &receiver,
        state_event(server.id.clone(), ServerState::Ready),
    );
    assert_eq!(launcher.launches.load(Ordering::SeqCst), 2);
    host.stop(&server.id);
    assert_eq!(host.state(&server.id), None);
    host.shutdown();
}

#[test]
fn requests_to_an_unknown_server_or_document_are_refused() {
    let root = PathBuf::from("/work/app");
    let (host, _receiver, _) = host_with(recording(Arc::default(), None), options());
    let server = server_for(&root);
    host.close(&server.id, "file:///work/app/a.ts");
    assert!(host
        .change(&server.id, "file:///work/app/a.ts", 1, &[])
        .is_err());
    assert!(host.live_servers().is_empty());
    host.shutdown();
}
