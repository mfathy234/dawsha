//! Debug sessions against an in-process fake adapter: start and handshake, breakpoints, a stop, stack, scopes, variables, evaluate, and close. No real debugger runs.

mod common;

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::{folder_text, temp_folder};
use dawsha_debug::breakpoints::BreakpointStore;
use dawsha_debug::dap::framing::{encode_message, FrameParser};
use dawsha_debug::dap::launcher::{Adapter, AdapterOpener, AdapterSpec, TransportKind};
use dawsha_debug::model::{ExceptionFilter, SourceBreakpoint};
use dawsha_debug::protocol::EvalContext;
use dawsha_debug::session::{DebugLaunchRequest, Family, LaunchKind};
use dawsha_debug::sessions::DebugSessions;
use dawsha_debug::DebugResult;
use serde_json::{json, Value};

struct FakeOpener {
    replies: Mutex<Option<Adapter>>,
}

impl AdapterOpener for FakeOpener {
    fn open(&self, _spec: &AdapterSpec) -> DebugResult<Adapter> {
        self.replies
            .lock()
            .expect("opener")
            .take()
            .ok_or_else(|| dawsha_debug::ServiceError::new("opened twice"))
    }
}

fn reply(writer: &Mutex<Box<dyn Write + Send>>, message: Value) {
    let mut guard = writer.lock().expect("writer");
    let _ = guard.write_all(&encode_message(&message));
    let _ = guard.flush();
}

fn answer(writer: &Mutex<Box<dyn Write + Send>>, request: &Value, success: bool, body: Value) {
    reply(
        writer,
        json!({"seq": 1000, "type": "response", "request_seq": request["seq"], "success": success, "command": request["command"], "body": body}),
    );
}

fn fake_adapter(root: String) -> Adapter {
    let (client_reader, adapter_writer) = std::io::pipe().expect("pipe");
    let (adapter_reader, client_writer) = std::io::pipe().expect("pipe");
    let writer: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(Box::new(adapter_writer)));
    thread::spawn(move || {
        let mut reader: Box<dyn Read + Send> = Box::new(adapter_reader);
        let mut parser = FrameParser::new();
        let mut buffer = [0u8; 2048];
        loop {
            let read = match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            for frame in parser.push(&buffer[..read]).into_iter().flatten() {
                if handle(&writer, &root, &frame) {
                    return;
                }
            }
        }
    });
    Adapter {
        reader: Box::new(client_reader),
        writer: Box::new(client_writer),
        close: Arc::new(|| {}),
        pid: None,
        tail: Arc::new(String::new),
        sibling: None,
    }
}

fn handle(writer: &Mutex<Box<dyn Write + Send>>, root: &str, request: &Value) -> bool {
    if request["type"] != "request" {
        return false;
    }
    match request["command"].as_str().unwrap_or_default() {
        "initialize" => {
            answer(
                writer,
                request,
                true,
                json!({"supportsConfigurationDoneRequest": true}),
            );
            reply(
                writer,
                json!({"seq": 2000, "type": "event", "event": "initialized", "body": {}}),
            );
        }
        "disconnect" => {
            answer(writer, request, true, json!({}));
            return true;
        }
        "launch" | "attach" | "setExceptionBreakpoints" => answer(writer, request, true, json!({})),
        "setBreakpoints" => {
            let lines = request["arguments"]["breakpoints"]
                .as_array()
                .map(|items| items.len())
                .unwrap_or(0);
            let verified: Vec<Value> = (0..lines).map(|_| json!({"verified": true})).collect();
            answer(writer, request, true, json!({"breakpoints": verified}));
        }
        "configurationDone" => {
            answer(writer, request, true, json!({}));
            reply(
                writer,
                json!({"seq": 2001, "type": "event", "event": "stopped", "body": {"reason": "breakpoint", "threadId": 1, "description": "Paused on breakpoint"}}),
            );
        }
        "stackTrace" => answer(
            writer,
            request,
            true,
            json!({"totalFrames": 1, "stackFrames": [{"id": 10, "name": "main", "line": 3, "column": 1, "source": {"path": format!("{root}\\src\\app.py")}}]}),
        ),
        "scopes" => answer(
            writer,
            request,
            true,
            json!({"scopes": [{"name": "Locals", "variablesReference": 20, "expensive": false}]}),
        ),
        "variables" => answer(
            writer,
            request,
            true,
            json!({"variables": [{"name": "greeting", "value": "'مرحبا'", "variablesReference": 0}]}),
        ),
        "evaluate" => answer(
            writer,
            request,
            true,
            json!({"result": "2", "variablesReference": 0}),
        ),
        _ => answer(writer, request, false, json!({})),
    }
    false
}

fn request_for(folder: &str, id: &str) -> DebugLaunchRequest {
    DebugLaunchRequest {
        folder: folder.to_string(),
        app_id: id.to_string(),
        name: "API".into(),
        adapter: AdapterSpec {
            transport: TransportKind::Stdio,
            command: "fake-adapter".into(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            host: None,
            port: None,
        },
        family: Family::Fake,
        request: LaunchKind::Launch,
        args: json!({"program": "app.py"}),
        root: folder.to_string(),
        breakpoints: vec![(
            "src/app.py".to_string(),
            vec![SourceBreakpoint {
                line: 3,
                enabled: true,
                condition: None,
                hit_condition: None,
                log_message: None,
            }],
        )],
        exceptions: vec![ExceptionFilter {
            id: "uncaught".into(),
            label: "Uncaught".into(),
            enabled: true,
        }],
    }
}

#[test]
fn session_starts_stops_and_inspects_through_the_fake_adapter() {
    let root = temp_folder("session-fake");
    let folder = folder_text(&root);
    let adapter = fake_adapter(folder.clone());
    let opener = Arc::new(FakeOpener {
        replies: Mutex::new(Some(adapter)),
    });
    let store = Arc::new(BreakpointStore::new(root.join("breakpoints.json")));
    let sessions = DebugSessions::new(opener, store);
    let started = sessions
        .start(request_for(&folder, "app-1"))
        .expect("start");
    let session = started.id.clone();
    let deadline = Instant::now() + Duration::from_secs(5);
    let page = loop {
        match sessions.stack(&session, 0) {
            Ok(page) => break page,
            Err(error) if Instant::now() < deadline => {
                let _ = error;
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => panic!("stack never came: {}", error.message()),
        }
    };
    assert_eq!(page.frames[0].name, "main");
    assert_eq!(page.frames[0].file.as_deref(), Some("src/app.py"));
    let scopes = sessions
        .scopes(&session, page.frames[0].id)
        .expect("scopes");
    assert_eq!(scopes[0].name, "Locals");
    let variables = sessions
        .variables(&session, scopes[0].reference, 0)
        .expect("variables");
    assert_eq!(variables.items[0].name, "greeting");
    assert_eq!(variables.items[0].value, "'مرحبا'");
    let result = sessions
        .evaluate(
            &session,
            Some(page.frames[0].id),
            "1 + 1",
            EvalContext::Watch,
        )
        .expect("evaluate");
    assert_eq!(result.value, "2");
    sessions.close(&session).expect("close");
}

#[test]
fn saved_breakpoints_are_read_back_for_a_folder() {
    let root = temp_folder("session-saved");
    let folder = folder_text(&root);
    let store = Arc::new(BreakpointStore::new(root.join("breakpoints.json")));
    store
        .set_file(
            &folder,
            "src/app.py",
            vec![SourceBreakpoint {
                line: 7,
                enabled: true,
                condition: None,
                hit_condition: None,
                log_message: None,
            }],
        )
        .expect("set");
    let sessions = DebugSessions::new(
        Arc::new(FakeOpener {
            replies: Mutex::new(None),
        }),
        store,
    );
    let saved = sessions.saved(&folder).expect("saved");
    assert_eq!(saved.files[0].1[0].line, 7);
}
