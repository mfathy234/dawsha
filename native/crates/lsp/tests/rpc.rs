mod common;

use common::{fake_transport, Answer, Respond};
use dawsha_lsp::rpc::{wait_for, Handler, Incoming, Rpc, REQUEST_CANCELLED};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn connect(respond: Respond, handler: Handler) -> (Rpc, Arc<AtomicBool>) {
    let transport = fake_transport(respond);
    let closed = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&closed);
    let rpc = Rpc::connect(
        transport.input,
        transport.output,
        handler,
        Box::new(move || flag.store(true, Ordering::SeqCst)),
    );
    (rpc, closed)
}

fn quiet() -> Handler {
    Arc::new(|_| Value::Null)
}

#[test]
fn a_request_gets_its_result() {
    let respond: Respond = Arc::new(|method, params, _| match method {
        "echo" => Answer::Result(params.clone()),
        _ => Answer::Silent,
    });
    let (rpc, _) = connect(respond, quiet());
    let (_, receiver) = rpc
        .request("echo", json!({ "word": "مرحبا" }))
        .expect("send");
    let reply = wait_for(&receiver, Duration::from_secs(5)).expect("answer in time");
    assert_eq!(reply, Ok(json!({ "word": "مرحبا" })));
    rpc.notify("exit", Value::Null).expect("exit");
}

#[test]
fn an_error_answer_carries_its_code_and_message() {
    let respond: Respond = Arc::new(|_, _, _| Answer::Error(-32602, "bad params"));
    let (rpc, _) = connect(respond, quiet());
    let (_, receiver) = rpc.request("anything", json!({})).expect("send");
    let error = wait_for(&receiver, Duration::from_secs(5))
        .expect("answer")
        .expect_err("error answer");
    assert_eq!(error.code, Some(-32602));
    assert_eq!(error.message, "bad params");
    assert!(!error.is_cancelled());
}

#[test]
fn a_silent_server_times_out_and_a_cancel_answers_the_waiter() {
    let respond: Respond = Arc::new(|_, _, _| Answer::Silent);
    let (rpc, _) = connect(respond, quiet());
    let (id, receiver) = rpc.request("slow", json!({})).expect("send");
    assert!(wait_for(&receiver, Duration::from_millis(50)).is_none());
    rpc.cancel(id);
    let error = wait_for(&receiver, Duration::from_secs(5))
        .expect("cancel answer")
        .expect_err("cancelled");
    assert_eq!(error.code, Some(REQUEST_CANCELLED));
    assert!(error.is_cancelled());
}

#[test]
fn server_notifications_and_requests_reach_the_handler() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&seen);
    let handler: Handler = Arc::new(move |incoming| {
        let mut log = record.lock().expect("log");
        match &incoming {
            Incoming::Notification { method, .. } => log.push(method.clone()),
            Incoming::Request { method, .. } => log.push(method.clone()),
        }
        match incoming {
            Incoming::Request { method, params, .. } if method == "workspace/configuration" => {
                Value::Array(vec![
                    Value::Null;
                    params["items"].as_array().map_or(0, Vec::len)
                ])
            }
            _ => Value::Null,
        }
    });
    let respond: Respond = Arc::new(|method, _, send| match method {
        "ping" => {
            send(
                json!({ "jsonrpc": "2.0", "method": "window/logMessage", "params": { "message": "hi" } }),
            );
            send(
                json!({ "jsonrpc": "2.0", "id": 900, "method": "workspace/configuration", "params": { "items": [{}, {}] } }),
            );
            Answer::Result(Value::Null)
        }
        _ => Answer::Silent,
    });
    let (rpc, _) = connect(respond, handler);
    let (_, receiver) = rpc.request("ping", json!({})).expect("send");
    wait_for(&receiver, Duration::from_secs(5))
        .expect("answer")
        .expect("ok");
    let names = seen.lock().expect("log").clone();
    assert!(names.contains(&"window/logMessage".to_string()));
    assert!(names.contains(&"workspace/configuration".to_string()));
}

#[test]
fn a_closed_server_fails_waiting_requests_and_runs_on_close() {
    let respond: Respond = Arc::new(|method, _, _| match method {
        "quit" => Answer::Exit,
        _ => Answer::Silent,
    });
    let (rpc, closed) = connect(respond, quiet());
    let (_, receiver) = rpc.request("quit", json!({})).expect("send");
    let error = wait_for(&receiver, Duration::from_secs(5))
        .expect("failure answer")
        .expect_err("closed");
    assert!(error.message.contains("closed"));
    for _ in 0..200 {
        if closed.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(closed.load(Ordering::SeqCst));
    assert!(rpc.is_closed());
    assert!(rpc.request("after", json!({})).is_err());
}
