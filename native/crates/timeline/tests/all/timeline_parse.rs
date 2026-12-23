//! Ports tests/unit/timelineParse.test.ts: tool classification, patch counts, and the Claude and Codex parsers.

use chrono::{TimeZone, Utc};
use dawsha_timeline::parse::{create_line_parser, parse_timeline, LineAgent};
use dawsha_timeline::timeline::{EditStatus, TimelineEvent, TimelineKind};
use serde_json::{json, Value};

fn stamp(second: u32) -> String {
    Utc.with_ymd_and_hms(2026, 10, 8, 9, 0, second)
        .single()
        .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_default()
}

fn at(second: u32) -> i64 {
    Utc.with_ymd_and_hms(2026, 10, 8, 9, 0, second)
        .single()
        .map(|t| t.timestamp_millis())
        .unwrap_or_default()
}

fn lines(records: &[Value]) -> String {
    records.iter().map(|record| format!("{record}\n")).collect()
}

fn kinds(events: &[TimelineEvent]) -> Vec<TimelineKind> {
    events.iter().map(|event| event.kind).collect()
}

fn claude_timeline() -> String {
    lines(&[
        json!({ "type": "user", "timestamp": stamp(0), "message": { "content": "Add retry to the sender" } }),
        json!({ "type": "user", "isMeta": true, "timestamp": stamp(1), "message": { "content": "meta" } }),
        json!({ "type": "assistant", "timestamp": stamp(10), "message": { "content": [{ "type": "text", "text": "On it." }, { "type": "tool_use", "id": "r1", "name": "Read", "input": { "file_path": "src/sender.ts" } }] } }),
        json!({ "type": "assistant", "timestamp": stamp(20), "message": { "content": [{ "type": "tool_use", "id": "e1", "name": "Edit", "input": { "file_path": "src/sender.ts", "old_string": "a", "new_string": "b\nc" } }] } }),
        json!({ "type": "user", "timestamp": stamp(21), "toolUseResult": { "structuredPatch": [{ "lines": [" keep", "-a", "+b", "+c", "+d"] }] }, "message": { "content": [{ "type": "tool_result", "tool_use_id": "e1", "content": "ok" }] } }),
        json!({ "type": "assistant", "timestamp": stamp(30), "message": { "content": [{ "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "npm test" } }] } }),
        json!({ "type": "user", "timestamp": stamp(40), "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "is_error": true, "content": [{ "type": "text", "text": "Tests  1 failed | 23 passed (24)" }] }] } }),
        json!({ "type": "assistant", "timestamp": stamp(50), "message": { "content": [{ "type": "tool_use", "id": "c1", "name": "Bash", "input": { "command": "ls missing" } }] } }),
        json!({ "type": "user", "timestamp": stamp(51), "message": { "content": [{ "type": "tool_result", "tool_use_id": "c1", "is_error": true, "content": "ls: cannot access missing" }] } }),
    ])
}

#[test]
fn extracts_prompts_replies_reads_edits_tests_commands_and_errors_with_timestamps() {
    let events = parse_timeline(LineAgent::Claude, &claude_timeline());
    assert_eq!(
        kinds(&events),
        vec![
            TimelineKind::Prompt,
            TimelineKind::Reply,
            TimelineKind::Read,
            TimelineKind::Edit,
            TimelineKind::Test,
            TimelineKind::Command,
            TimelineKind::Error
        ]
    );
    assert_eq!(
        (events[0].at, events[0].text.as_str()),
        (at(0), "Add retry to the sender")
    );
    assert_eq!(events[2].paths, Some(vec!["src/sender.ts".to_string()]));
    assert_eq!(
        (
            events[3].path.as_deref(),
            events[3].added,
            events[3].removed
        ),
        (Some("src/sender.ts"), Some(3), Some(1))
    );
    assert_eq!(events[3].edit_status, Some(EditStatus::Succeeded));
    assert_eq!(
        (
            events[4].command.as_deref(),
            events[4].passed,
            events[4].failed,
            events[4].ok
        ),
        (Some("npm test"), Some(23), Some(1), Some(false))
    );
    assert_eq!(events[4].text, "23 passed · 1 failed");
    assert_eq!(
        (events[6].at, events[6].text.as_str()),
        (at(51), "ls: cannot access missing")
    );
}

#[test]
fn skips_sidechains_and_unparsable_lines() {
    let noisy = format!(
        "not json\n{}",
        lines(&[
            json!({ "type": "user", "isSidechain": true, "timestamp": stamp(0), "message": { "content": "hidden" } })
        ])
    );
    assert!(parse_timeline(LineAgent::Claude, &noisy).is_empty());
}

fn codex_shell(call_id: &str, second: u32) -> Value {
    json!({
        "type": "response_item",
        "timestamp": stamp(second),
        "payload": { "type": "function_call", "name": "shell", "call_id": call_id, "arguments": json!({ "command": ["bash", "-lc", "pytest -q"] }).to_string() }
    })
}

#[test]
fn extracts_prompts_test_runs_patches_replies_and_errors_from_codex() {
    let text = lines(&[
        json!({ "type": "event_msg", "timestamp": stamp(0), "payload": { "type": "user_message", "message": "Fix the flaky test" } }),
        codex_shell("c1", 5),
        json!({ "type": "response_item", "timestamp": stamp(8), "payload": { "type": "function_call_output", "call_id": "c1", "output": json!({ "output": "=== 1 failed, 4 passed in 1s ===", "metadata": { "exit_code": 1 } }).to_string() } }),
        json!({ "type": "response_item", "timestamp": stamp(12), "payload": { "type": "custom_tool_call", "name": "apply_patch", "call_id": "p1", "input": "*** Begin Patch\n*** Update File: tests/a.py\n-x\n+y\n*** End Patch" } }),
        json!({ "type": "response_item", "timestamp": stamp(13), "payload": { "type": "custom_tool_call_output", "call_id": "p1", "output": "done" } }),
        codex_shell("c2", 15),
        json!({ "type": "response_item", "timestamp": stamp(18), "payload": { "type": "function_call_output", "call_id": "c2", "output": "Exit code: 0\nWall time: 1 seconds\nOutput:\n5 passed in 1s" } }),
        json!({ "type": "event_msg", "timestamp": stamp(20), "payload": { "type": "agent_message", "message": "Fixed." } }),
        json!({ "type": "event_msg", "timestamp": stamp(25), "payload": { "type": "error", "message": "stream disconnected" } }),
    ]);
    let events = parse_timeline(LineAgent::Codex, &text);
    assert_eq!(
        kinds(&events),
        vec![
            TimelineKind::Prompt,
            TimelineKind::Test,
            TimelineKind::Edit,
            TimelineKind::Test,
            TimelineKind::Reply,
            TimelineKind::Error
        ]
    );
    assert_eq!(
        (events[1].passed, events[1].failed, events[1].ok),
        (Some(4), Some(1), Some(false))
    );
    assert_eq!(
        (
            events[2].path.as_deref(),
            events[2].added,
            events[2].removed
        ),
        (Some("tests/a.py"), Some(1), Some(1))
    );
    assert_eq!(
        (events[3].passed, events[3].ok, events[3].text.as_str()),
        (Some(5), Some(true), "5 passed")
    );
    assert_eq!(events[5].text, "stream disconnected");
}

fn parser_records() -> Vec<Value> {
    vec![
        json!({ "type": "user", "timestamp": stamp(0), "message": { "content": "Run the tests" } }),
        json!({ "type": "assistant", "timestamp": stamp(5), "message": { "content": [{ "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "npm test" } }] } }),
        json!({ "type": "user", "timestamp": stamp(9), "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": "Tests  24 passed (24)" }] } }),
        json!({ "type": "user", "timestamp": stamp(20), "message": { "content": "Thanks" } }),
    ]
}

#[test]
fn gives_the_same_events_when_the_log_is_fed_in_pieces_even_when_a_result_lands_in_a_later_piece() {
    let records = parser_records();
    let whole = parse_timeline(LineAgent::Claude, &lines(&records));
    let mut parser = create_line_parser(LineAgent::Claude);
    parser.feed(&lines(&records[..2]));
    assert_eq!(
        parser
            .events()
            .iter()
            .find(|e| e.is_kind(TimelineKind::Test))
            .and_then(|e| e.ok),
        None
    );
    parser.feed(&lines(&records[2..3]));
    parser.feed(&lines(&records[3..]));
    assert_eq!(parser.events(), whole);
    assert_eq!(
        parser
            .events()
            .iter()
            .find(|e| e.is_kind(TimelineKind::Test))
            .map(|e| (e.passed, e.ok)),
        Some((Some(24), Some(true)))
    );
}
