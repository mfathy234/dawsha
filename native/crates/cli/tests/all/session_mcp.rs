//! The plan and checks tools reach the window only with validated words.

use dawsha_cli::session_mcp::request_args;
use serde_json::json;

#[test]
fn only_validated_words_reach_the_window() {
    let set = request_args(
        "plan_set",
        &json!({ "steps": [{ "text": " Read it " }, { "text": "Fix it", "status": "in_progress" }] }),
    )
    .expect("a plan");
    assert_eq!(set[..2], ["plan", "set"]);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&set[2]).expect("json"),
        json!([{ "text": "Read it", "status": "pending" }, { "text": "Fix it", "status": "in_progress" }])
    );
    for (name, input) in [
        ("plan_set", json!({ "steps": [] })),
        ("plan_set", json!({ "steps": [{ "text": "a\u{1b}[2J" }] })),
        ("plan_step", json!({ "step": 0, "status": "completed" })),
        ("plan_step", json!({ "step": 1, "status": "gone" })),
        ("todos_add", json!({ "text": "a", "project": "other" })),
        ("checks_run", json!({ "command": "del" })),
        ("checks_delete", json!({})),
    ] {
        assert!(request_args(name, &input).is_err(), "{name} {input}");
    }
}

#[test]
fn the_notes_tools_cannot_name_another_project_or_delete() {
    use dawsha_cli::notes_mcp::request_args;
    assert_eq!(
        request_args("notes_check", &json!({ "id": "a", "done": true })).expect("words"),
        ["notes", "check", "a", "true"]
    );
    for (name, input) in [
        ("notes_delete", json!({ "id": "a" })),
        ("notes_add", json!({ "title": "a", "project": "other" })),
        ("notes_add", json!({ "title": "a\u{1b}[2J" })),
        ("notes_add", json!({ "title": "a", "author": "the person" })),
        ("notes_edit", json!({ "id": "a" })),
        (
            "notes_link",
            json!({ "id": "a", "session": "this", "run": "r", "task": "t" }),
        ),
    ] {
        assert!(request_args(name, &input).is_err(), "{name} {input}");
    }
}

#[test]
fn the_database_tools_send_only_checked_words() {
    use dawsha_cli::db_mcp::request_args;
    assert_eq!(
        request_args(
            "db_run_query",
            &json!({ "connection": "Shop", "sql": "SELECT 1\nFROM t" })
        )
        .expect("words"),
        ["db", "run", "Shop", "SELECT 1\nFROM t", ""]
    );
    for (name, input) in [
        ("db_allow", json!({})),
        ("db_run_query", json!({ "connection": "Shop" })),
        (
            "db_run_query",
            json!({ "connection": "Shop", "sql": "DELETE FROM t", "confirmed": true }),
        ),
        (
            "db_write_query",
            json!({ "connection": "Shop", "sql": "a\u{1b}[2J" }),
        ),
        ("db_tables", json!({ "connection": "" })),
        ("db_result", json!({ "session": "2" })),
    ] {
        assert!(request_args(name, &input).is_err(), "{name} {input}");
    }
}

#[test]
fn database_session_start_uses_only_the_window_brief() {
    use dawsha_cli::db_mcp::{serve_db, start_args, INSTRUCTIONS};
    use std::io::Cursor;
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\"}}\n"
    );
    let mut output = Vec::new();
    assert_eq!(start_args(), ["db", "brief"]);
    serve_db(
        Cursor::new(input),
        &mut output,
        |_| panic!("initialization must not call a tool"),
        || Some("Shop (postgres). Asked at first use: Cache (redis).".into()),
    )
    .expect("serve database MCP");
    let response: serde_json::Value = serde_json::from_slice(&output).expect("JSON reply");
    assert_eq!(
        response["result"]["instructions"],
        "Shop (postgres). Asked at first use: Cache (redis)."
    );
    assert!(!response.to_string().contains("password"));
    assert!(INSTRUCTIONS.contains("not a shell client"));
}
