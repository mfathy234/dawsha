//! Stdio protocol tests for the missions MCP module, using a fake window-pipe handler.

use dawsha_cli::missions_mcp::{request_args, serve_stdio};
use dawsha_cli::Reply;
use std::io::Cursor;

fn call(id: u64, name: &str, arguments: serde_json::Value) -> String {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": arguments }
    })
    .to_string()
}

#[test]
fn tools_forward_only_validated_mission_arguments_to_the_fake_window() {
    let args = request_args("missions_status", &serde_json::json!({"id":"mission-abc"}))
        .expect("valid status request");
    assert_eq!(args, vec!["missions", "status", "mission-abc"]);
    assert_eq!(
        request_args("missions_status", &serde_json::json!({"id":"../etc"})),
        Err("Give a mission id from missions_list.".into())
    );

    let input = format!(
        "{}\n{}\n",
        call(1, "missions_list", serde_json::json!({})),
        call(
            2,
            "missions_draft",
            serde_json::json!({"document":"# مرحبا\n- Do it"})
        )
    );
    let mut output = Vec::new();
    let mut seen = Vec::new();
    serve_stdio(Cursor::new(input), &mut output, |args| {
        seen.push(args);
        Ok(Reply {
            ok: true,
            exit: 0,
            out: "draft saved".into(),
        })
    })
    .expect("serve MCP requests");
    assert_eq!(
        seen,
        vec![
            vec!["missions", "list"],
            vec!["missions", "draft", "# مرحبا\n- Do it"]
        ]
    );
    let lines = String::from_utf8(output).expect("UTF-8 responses");
    assert!(lines.contains("\"isError\":false"));
}

#[test]
fn invalid_tool_arguments_are_rejected_before_the_window_callback() {
    for value in [
        serde_json::json!({"extra":true}),
        serde_json::json!({"document":" "}),
        serde_json::json!({"document":"x", "projectIds":["a"]}),
        serde_json::json!({"document":"x\u{0000}y"}),
        serde_json::json!({"document":"€".repeat(42667)}),
    ] {
        assert!(request_args("missions_draft", &value).is_err());
    }
    assert!(request_args("missions_status", &serde_json::json!({"id":"../etc"})).is_err());
}

#[test]
fn stdio_lists_three_tools_and_returns_not_running_as_a_tool_error() {
    let input = format!(
        "{}\n{}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}",
        call(2, "missions_list", serde_json::json!({}))
    );
    let mut output = Vec::new();
    serve_stdio(Cursor::new(input), &mut output, |_| {
        Ok(Reply {
            ok: false,
            exit: 1,
            out: "Dawsha is not running.".into(),
        })
    })
    .expect("serve MCP request");
    let lines = String::from_utf8(output).expect("UTF-8 responses");
    let responses: Vec<serde_json::Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON response"))
        .collect();
    assert_eq!(
        responses[0]["result"]["tools"].as_array().map(Vec::len),
        Some(3)
    );
    assert_eq!(
        responses[1]["result"]["content"][0]["text"],
        "Dawsha is not running."
    );
    assert_eq!(responses[1]["result"]["isError"], true);
}
