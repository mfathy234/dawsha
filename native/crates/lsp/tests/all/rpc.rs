use crate::common::{fake_transport, Answer, Respond};
use dawsha_lsp::rpc::{wait_for, Handler, Rpc};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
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
