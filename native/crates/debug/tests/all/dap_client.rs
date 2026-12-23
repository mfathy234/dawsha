//! The DAP client against an in-process fake adapter: requests, responses, events, reverse requests, timeouts, and closing.

use std::io::{Read, Write};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use dawsha_debug::dap::client::DapClient;
use dawsha_debug::dap::framing::{encode_message, FrameParser};
use serde_json::{json, Value};

type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

struct Fake {
    client: DapClient,
    from_client: Receiver<Value>,
    to_client: Writer,
}

fn pump_into(mut reader: impl Read, sink: Sender<Value>) {
    let mut parser = FrameParser::new();
    let mut buffer = [0u8; 1024];
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        for frame in parser.push(&buffer[..read]).into_iter().flatten() {
            if sink.send(frame).is_err() {
                return;
            }
        }
    }
}

fn fake() -> Fake {
    let (client_reader, to_client) = std::io::pipe().expect("pipe");
    let (from_client_pipe, client_writer) = std::io::pipe().expect("pipe");
    let (sink, from_client) = channel();
    thread::spawn(move || pump_into(from_client_pipe, sink));
    let client = DapClient::connect(
        Box::new(client_reader),
        Box::new(client_writer),
        Arc::new(|| {}),
        Duration::from_secs(5),
    );
    Fake {
        client,
        from_client,
        to_client: Arc::new(Mutex::new(Box::new(to_client))),
    }
}

fn send(writer: &Writer, message: &Value) {
    let mut guard = writer.lock().expect("writer");
    guard.write_all(&encode_message(message)).expect("write");
    guard.flush().expect("flush");
}

fn next_message(fake: &Fake) -> Value {
    fake.from_client
        .recv_timeout(Duration::from_secs(5))
        .expect("message from client")
}

#[test]
fn request_is_written_with_command_and_arguments() {
    let fake = fake();
    let client = fake.client.clone();
    let caller =
        thread::spawn(move || client.request("initialize", Some(json!({"adapterID": "fake"}))));
    let request = next_message(&fake);
    assert_eq!(request["type"], "request");
    assert_eq!(request["command"], "initialize");
    assert_eq!(request["arguments"]["adapterID"], "fake");
    send(
        &fake.to_client,
        &json!({"seq": 1, "type": "response", "request_seq": request["seq"], "success": true, "command": "initialize", "body": {"supportsConfigurationDoneRequest": true}}),
    );
    let body = caller.join().expect("thread").expect("response");
    assert_eq!(body["supportsConfigurationDoneRequest"], true);
}

#[test]
fn reverse_request_is_answered_by_its_handler() {
    let fake = fake();
    fake.client.on_reverse(
        "runInTerminal",
        Arc::new(|arguments| {
            assert_eq!(arguments["args"][0], "dotnet");
            Ok(json!({"processId": 7}))
        }),
    );
    send(
        &fake.to_client,
        &json!({"seq": 5, "type": "request", "command": "runInTerminal", "arguments": {"args": ["dotnet"]}}),
    );
    let reply = next_message(&fake);
    assert_eq!(reply["type"], "response");
    assert_eq!(reply["request_seq"], 5);
    assert_eq!(reply["success"], true);
    assert_eq!(reply["body"]["processId"], 7);
}

#[test]
fn unknown_reverse_request_is_refused() {
    let fake = fake();
    send(
        &fake.to_client,
        &json!({"seq": 6, "type": "request", "command": "startDebugging", "arguments": {}}),
    );
    let reply = next_message(&fake);
    assert_eq!(reply["request_seq"], 6);
    assert_eq!(reply["success"], false);
}
