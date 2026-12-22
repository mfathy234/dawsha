mod common;

use common::{always, temp_dir, write, Answer, FakeDeps, FakeLauncher, Respond};
use dawsha_lsp::host::HostOptions;
use dawsha_lsp::nav_client::{LspNavClient, NavPosition, NavQuery, NavState};
use dawsha_lsp::service::{DiagnosticsEvent, LspService, ServiceSink, StateEvent};
use dawsha_lsp::types::{Language, ServerState};
use serde_json::{json, Value};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

struct TsDeps;

impl dawsha_lsp::servers::DetectDeps for TsDeps {
    fn find_executable(&self, _name: &str) -> Option<std::path::PathBuf> {
        None
    }
    fn can_install_csharp(&self) -> bool {
        false
    }
    fn bundled_typescript(&self) -> Option<dawsha_lsp::servers::Bundled> {
        Some(dawsha_lsp::servers::Bundled {
            cli: std::path::PathBuf::from("/fake/tsserver/cli.mjs"),
            tsserver: std::path::PathBuf::from("/fake/tsserver/tsserver.js"),
        })
    }
    fn exists(&self, _path: &std::path::Path) -> bool {
        false
    }
    fn workspace_typescript_approved(
        &self,
        _folder: &std::path::Path,
        _tsserver: &std::path::Path,
    ) -> bool {
        false
    }
    fn solution_for(
        &self,
        _folder: &std::path::Path,
        _file: &std::path::Path,
    ) -> Option<std::path::PathBuf> {
        None
    }
    fn node(&self) -> Option<dawsha_lsp::servers::NodeCommand> {
        Some(dawsha_lsp::servers::NodeCommand {
            command: "/fake/node".into(),
            env: Vec::new(),
        })
    }
    fn log_directory(&self, root: &std::path::Path) -> std::path::PathBuf {
        root.join("logs")
    }
}

struct Sink {
    states: Mutex<mpsc::Sender<StateEvent>>,
    diagnostics: Mutex<mpsc::Sender<DiagnosticsEvent>>,
}

impl ServiceSink for Sink {
    fn diagnostics(&self, event: DiagnosticsEvent) {
        if let Ok(tx) = self.diagnostics.lock() {
            let _ = tx.send(event);
        }
    }
    fn state(&self, event: StateEvent) {
        if let Ok(tx) = self.states.lock() {
            let _ = tx.send(event);
        }
    }
}

fn service_with(
    respond: Respond,
    tools: Vec<&'static str>,
) -> (LspService, mpsc::Receiver<StateEvent>) {
    let (state_tx, state_rx) = mpsc::channel();
    let (diag_tx, _diag_rx) = mpsc::channel();
    let sink = Sink {
        states: Mutex::new(state_tx),
        diagnostics: Mutex::new(diag_tx),
    };
    let options = HostOptions {
        idle: Duration::from_secs(600),
        max_per_language: 2,
        request: Duration::from_secs(5),
        start: Duration::from_secs(5),
        stop: Duration::from_millis(200),
    };
    let service = LspService::new(
        options,
        Arc::new(FakeLauncher::new(respond)),
        Arc::new(FakeDeps { tools }),
        Arc::new(sink),
    );
    (service, state_rx)
}

fn wait_state(receiver: &mpsc::Receiver<StateEvent>, state: ServerState) -> StateEvent {
    loop {
        let event = receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("a state in time");
        if event.state.state == state {
            return event;
        }
    }
}

#[test]
fn opening_a_python_file_with_a_server_reports_starting_then_ready() {
    let folder = temp_dir("svc-python");
    let folder_text = folder.to_string_lossy().into_owned();
    write(&folder, "a.py", "x = 1\n");
    let (service, states) = service_with(always(json!(null)), vec!["pyright-langserver"]);
    let state = service
        .open(&folder_text, "a.py", 1, "x = 1\n".to_string())
        .expect("a python document");
    assert_eq!(state.language, Language::Python);
    assert_eq!(state.state, ServerState::Starting);
    assert_eq!(state.server.as_deref(), Some("pyright"));
    let ready = wait_state(&states, ServerState::Ready);
    assert_eq!(ready.folder, folder_text);
    service.shutdown();
}

#[test]
fn a_file_without_a_server_language_is_not_opened() {
    let folder = temp_dir("svc-unsupported");
    let folder_text = folder.to_string_lossy().into_owned();
    write(&folder, "readme.md", "# hi");
    let (service, _states) = service_with(always(json!(null)), vec![]);
    assert!(service
        .open(&folder_text, "readme.md", 1, "# hi".to_string())
        .is_none());
}

#[test]
fn workspace_typescript_restart_uses_an_open_project_file_with_a_fake_server() {
    let folder = temp_dir("svc-ts-restart");
    write(&folder, "src/main.ts", "const value = 'عربي';\n");
    let folder_text = folder.to_string_lossy().into_owned();
    let (state_tx, _states) = mpsc::channel();
    let (diag_tx, _diag_rx) = mpsc::channel();
    let sink = Sink {
        states: Mutex::new(state_tx),
        diagnostics: Mutex::new(diag_tx),
    };
    let launcher = Arc::new(FakeLauncher::new(always(json!(null))));
    let options = HostOptions {
        idle: Duration::from_secs(600),
        max_per_language: 2,
        request: Duration::from_secs(5),
        start: Duration::from_secs(5),
        stop: Duration::from_millis(200),
    };
    let service = LspService::new(options, launcher.clone(), Arc::new(TsDeps), Arc::new(sink));
    assert!(service
        .open(
            &folder_text,
            "src/main.ts",
            1,
            "const value = 'عربي';\n".into()
        )
        .is_some());
    assert!(service
        .restart(
            &folder_text,
            "C:/project/node_modules/typescript/lib/tsserver.js"
        )
        .is_none());
    assert!(service.restart(&folder_text, "src/main.ts").is_some());
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while launcher.launches.load(std::sync::atomic::Ordering::SeqCst) < 2
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(launcher.launches.load(std::sync::atomic::Ordering::SeqCst) >= 2);
    service.shutdown();
}

#[test]
fn a_language_without_its_server_reports_missing_with_the_reason() {
    let folder = temp_dir("svc-missing");
    let folder_text = folder.to_string_lossy().into_owned();
    write(&folder, "a.py", "x = 1\n");
    let (service, _states) = service_with(always(json!(null)), vec![]);
    let state = service
        .open(&folder_text, "a.py", 1, "x = 1\n".to_string())
        .expect("state");
    assert_eq!(state.state, ServerState::Missing);
    assert_eq!(
        state.message.as_deref(),
        Some("No Python language server found.")
    );
    assert_eq!(state.can_install, Some(false));
}

#[test]
fn an_unknown_method_and_an_unsupported_file_are_refused_by_name() {
    let folder = temp_dir("svc-refuse");
    let folder_text = folder.to_string_lossy().into_owned();
    write(&folder, "a.py", "x = 1\n");
    write(&folder, "notes.txt", "plain");
    let (service, _states) = service_with(always(json!(null)), vec!["pyright-langserver"]);
    let method = service
        .ask(
            &folder_text,
            "a.py",
            "textDocument/unknown",
            json!({}),
            None,
            None,
        )
        .expect_err("refused");
    assert_eq!(method.message, "This language request is not supported.");
    let language = service
        .ask(
            &folder_text,
            "notes.txt",
            "textDocument/hover",
            json!({}),
            None,
            None,
        )
        .expect_err("refused");
    assert_eq!(language.message, "No language server serves this file.");
}

#[test]
fn a_request_cancelled_before_it_is_sent_never_reaches_the_server() {
    let folder = temp_dir("svc-cancel");
    let folder_text = folder.to_string_lossy().into_owned();
    write(&folder, "a.py", "x = 1\n");
    let (service, _states) = service_with(always(json!(null)), vec!["pyright-langserver"]);
    service.cancel(42);
    let failure = service
        .request(
            &folder_text,
            "a.py",
            "textDocument/hover",
            json!({ "position": { "line": 0, "character": 0 } }),
            42,
        )
        .expect_err("cancelled");
    assert!(failure.cancelled);
    service.shutdown();
}

#[test]
fn cancellable_navigation_requests_keep_the_callers_request_id() {
    let folder = temp_dir("svc-nav-cancel");
    let folder_text = folder.to_string_lossy().into_owned();
    write(&folder, "a.py", "value = 1\n");
    let (service, _states) = service_with(always(json!(null)), vec!["pyright-langserver"]);
    service.cancel(43);
    let failure = service
        .ask_cancellable(
            &folder_text,
            "a.py",
            "textDocument/definition",
            json!({ "position": { "line": 0, "character": 0 } }),
            None,
            43,
        )
        .expect_err("cancelled before it reaches the server");
    assert!(failure.cancelled);
    service.shutdown();
}

#[test]
fn a_definition_lookup_reaches_the_server_and_comes_back_as_a_location() {
    let folder = temp_dir("svc-definition");
    let folder_text = folder.to_string_lossy().into_owned();
    let file = write(&folder, "a.py", "value = 1\nprint(value)\n");
    let uri = dawsha_lsp::text::root_uri(&file);
    let respond: Respond = Arc::new(move |method, _params, _send| match method {
        "initialize" => Answer::Result(json!({ "capabilities": { "textDocumentSync": 2 } })),
        "shutdown" => Answer::Result(Value::Null),
        "textDocument/definition" => Answer::Result(
            json!([{ "uri": uri, "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 5 } } }]),
        ),
        _ => Answer::Silent,
    });
    let (service, _states) = service_with(respond, vec!["pyright-langserver"]);
    let service = Arc::new(service);
    let client = LspNavClient::new(Arc::clone(&service), folder_text.clone(), Language::Python);
    let text = "value = 1\nprint(value)\n";
    let position = NavPosition { line: 2, column: 7 };
    let locations = client
        .query(&file, text, position, NavQuery::Definition)
        .expect("definition");
    assert_eq!(locations.len(), 1);
    assert_eq!(locations[0].file, file.to_string_lossy().to_string());
    assert_eq!((locations[0].line, locations[0].column), (1, 1));
    assert!(!locations[0].outside);
    assert_eq!(client.state(), NavState::Ready);
    let outside = client.query(
        &std::env::temp_dir().join("elsewhere.py"),
        text,
        position,
        NavQuery::Definition,
    );
    assert!(outside.is_err());
    service.shutdown();
}

#[test]
fn a_stopped_navigation_client_reports_stopped() {
    let folder = temp_dir("svc-stopped-nav");
    let folder_text = folder.to_string_lossy().into_owned();
    let (service, _states) = service_with(always(json!(null)), vec![]);
    let client = LspNavClient::new(Arc::new(service), folder_text, Language::Python);
    client.stop();
    assert_eq!(client.state(), NavState::Stopped);
    assert!(client.warmed());
}
