//! The `dawsha-http` server: the handshake, each tool's words, and what bad input gets.

use dawsha_cli::http_mcp::{request_args, serve_stdio};
use serde_json::{json, Value};

fn talk(lines: &[Value], open: bool) -> Vec<Value> {
    let input: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let mut output = Vec::new();
    serve_stdio(input.as_bytes(), &mut output, |args| {
        if !open {
            return Err("Dawsha is not running.".into());
        }
        Ok(dawsha_cli::Reply {
            ok: true,
            exit: 0,
            out: args.join(" "),
        })
    })
    .unwrap();
    String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn call(id: u32, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}})
}

#[test]
fn the_handshake_lists_electrons_tools() {
    let out = talk(
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        ],
        true,
    );
    assert_eq!(out[0]["result"]["serverInfo"]["name"], "dawsha-http");
    let names: Vec<&str> = out[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "http_list",
            "http_envs",
            "http_run_request",
            "http_send",
            "http_last_response",
            "http_run_collection",
            "http_mock"
        ]
    );
}

#[test]
fn each_tool_becomes_the_words_of_dawsha_http() {
    let words = |name, input| request_args(name, &input).unwrap().join(" ");
    assert_eq!(words("http_list", json!({})), "http list");
    assert_eq!(words("http_envs", json!({})), "http envs");
    assert_eq!(words("http_last_response", json!({})), "http last 1");
    assert_eq!(
        words(
            "http_run_request",
            json!({"path": "A/B", "env": "dev", "variables": {"k": "v"}})
        ),
        "http run A/B --env=dev --var=k=v"
    );
    assert_eq!(
        words(
            "http_send",
            json!({"request": "GET https://x.test", "headers": ["A: b"], "data": "d"})
        ),
        "http send GET https://x.test --data=d --header=A: b"
    );
    assert_eq!(
        words(
            "http_run_collection",
            json!({"path": "A", "iterations": 2, "dataFile": "d.csv"})
        ),
        "http runner A --iterations=2 --data=d.csv"
    );
    assert_eq!(
        words("http_mock", json!({"action": "stop", "id": "m"})),
        "http mock stop m"
    );
}

#[test]
fn bad_input_unknown_tools_and_a_closed_window_get_plain_errors() {
    let out = talk(
        &[
            call(1, "http_run_request", json!({})),
            call(
                2,
                "http_send",
                json!({"request": "GET x", "cwd": "C:\\other"}),
            ),
            call(3, "http_erase", json!({})),
            call(4, "http_list", json!({})),
        ],
        false,
    );
    assert!(out[..3]
        .iter()
        .all(|reply| reply["error"]["code"] == -32602));
    assert_eq!(out[3]["error"]["message"], "Dawsha is not running.");
    let long = json!({"request": "x".repeat(dawsha_cli::MAX_REQUEST_BYTES)});
    let out = talk(
        &[call(1, "http_send", long), call(2, "http_list", json!({}))],
        true,
    );
    assert_eq!(out[0]["error"]["message"], "Request too large.");
}
