//! The words `dawsha-knowledge` says when a session starts it, and what a call may carry.

use dawsha_cli::knowledge_mcp::{quickly, request_args, serve_knowledge, INSTRUCTIONS};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn hello(output: &[u8]) -> Value {
    serde_json::from_slice(output).expect("JSON")
}

#[test]
fn a_start_carries_the_windows_words_and_never_waits_for_a_silent_window() {
    let request = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n";
    let mut output = Vec::new();
    let send = |_| Err("unused".to_string());
    serve_knowledge(&request[..], &mut output, send, || Some("facts".into())).expect("serves");
    assert_eq!(hello(&output)["result"]["instructions"], "facts");

    let started = Instant::now();
    let said = quickly(Duration::from_millis(50), || {
        std::thread::sleep(Duration::from_secs(5));
        Some("late".into())
    });
    assert_eq!(said, INSTRUCTIONS);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_call_with_an_unknown_or_oversized_argument_is_refused() {
    let fact = json!({ "kind": "rule", "title": "Branch from main" });
    assert!(request_args("knowledge_save", &fact).is_ok());
    for bad in [
        json!({ "kind": "rule", "title": "a", "state": "kept" }),
        json!({ "kind": "rule", "title": "a".repeat(121) }),
        json!({ "kind": "rule", "title": "two\nlines" }),
        json!({ "kind": "order", "title": "a" }),
    ] {
        assert!(request_args("knowledge_save", &bad).is_err(), "{bad}");
    }
    assert!(request_args("knowledge_delete", &json!({ "id": "K1" })).is_err());
}
