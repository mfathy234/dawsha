//! Ports tests/unit/timelineParse.test.ts: tool classification, patch counts, and the Claude and Codex parsers.

use chrono::{TimeZone, Utc};
use dawsha_timeline::parse::{create_line_parser, parse_timeline, LineAgent};
use dawsha_timeline::timeline::{EditStatus, TimelineEvent, TimelineKind};
use dawsha_timeline::tool::{classify_tool, line_count, parse_patch, EditPart, Tool};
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

fn edit_part(path: &str, added: u64, removed: u64) -> EditPart {
    EditPart {
        path: path.into(),
        added,
        removed,
    }
}

#[test]
fn classifies_reads_edits_and_commands_across_agents() {
    assert_eq!(
        classify_tool("Read", &json!({ "file_path": "a.ts" })),
        Some(Tool::Read {
            paths: vec!["a.ts".into()]
        })
    );
    assert_eq!(
        classify_tool("read_many_files", &json!({ "paths": ["a", "b"] })),
        Some(Tool::Read {
            paths: vec!["a".into(), "b".into()]
        })
    );
    assert_eq!(
        classify_tool(
            "Edit",
            &json!({ "file_path": "a.ts", "old_string": "x\ny", "new_string": "z" })
        ),
        Some(Tool::Edit {
            edits: vec![edit_part("a.ts", 1, 2)]
        })
    );
    assert_eq!(
        classify_tool(
            "Write",
            &json!({ "file_path": "b.ts", "content": "one\ntwo\nthree\n" })
        ),
        Some(Tool::Edit {
            edits: vec![edit_part("b.ts", 3, 0)]
        })
    );
    assert_eq!(
        classify_tool("shell", &json!({ "command": ["bash", "-lc", "npm test"] })),
        Some(Tool::Command {
            command: "npm test".into()
        })
    );
    assert_eq!(classify_tool("WebFetch", &json!({ "url": "x" })), None);
}

#[test]
fn sums_multiedit_parts_into_one_edit() {
    let input = json!({ "file_path": "a.ts", "edits": [{ "old_string": "a", "new_string": "b\nc" }, { "old_string": "d\ne", "new_string": "f" }] });
    assert_eq!(
        classify_tool("MultiEdit", &input),
        Some(Tool::Edit {
            edits: vec![edit_part("a.ts", 3, 3)]
        })
    );
}

#[test]
fn counts_added_and_removed_lines_per_file() {
    let patch = "*** Begin Patch\n*** Update File: src/a.ts\n@@\n-old\n+new\n+more\n*** Add File: src/b.ts\n+x\n*** End Patch";
    assert_eq!(
        parse_patch(patch),
        vec![edit_part("src/a.ts", 2, 1), edit_part("src/b.ts", 1, 0)]
    );
}

#[test]
fn ignores_a_trailing_newline_when_counting_lines() {
    assert_eq!(line_count(""), 0);
    assert_eq!(line_count("a\n"), 1);
    assert_eq!(line_count("a\nb"), 2);
}

fn claude_edit(name: &str, input: Value) -> String {
    lines(&[
        json!({ "type": "assistant", "timestamp": "2026-10-29T10:00:00Z", "message": { "content": [{ "type": "tool_use", "id": "t1", "name": name, "input": input }] } }),
    ])
}

#[test]
fn keeps_what_a_claude_edit_multiedit_and_write_wrote() {
    let edit = parse_timeline(
        LineAgent::Claude,
        &claude_edit(
            "Edit",
            json!({ "file_path": "a.ts", "old_string": "x", "new_string": "y\nz" }),
        ),
    );
    let change = edit
        .iter()
        .find(|e| e.is_kind(TimelineKind::Edit))
        .and_then(|e| e.change.clone());
    assert_eq!(
        change.map(|c| c.pieces.into_iter().map(|p| p.text).collect::<Vec<_>>()),
        Some(vec!["y\nz".to_string()])
    );
    let multi = parse_timeline(
        LineAgent::Claude,
        &claude_edit(
            "MultiEdit",
            json!({ "file_path": "a.ts", "edits": [{ "old_string": "a", "new_string": "b" }, { "old_string": "c", "new_string": "d" }] }),
        ),
    );
    assert_eq!(
        multi
            .iter()
            .find(|e| e.is_kind(TimelineKind::Edit))
            .and_then(|e| e.change.as_ref())
            .map(|c| c.pieces.len()),
        Some(2)
    );
    let write = parse_timeline(
        LineAgent::Claude,
        &claude_edit(
            "Write",
            json!({ "file_path": "a.ts", "content": "one\ntwo" }),
        ),
    );
    let written = write
        .iter()
        .find(|e| e.is_kind(TimelineKind::Edit))
        .and_then(|e| e.change.clone());
    assert_eq!(
        written.map(|c| (c.whole, c.pieces[0].text.clone())),
        Some((true, "one\ntwo".to_string()))
    );
}

#[test]
fn keeps_the_hunks_of_a_codex_apply_patch_one_change_per_file() {
    let patch = "*** Begin Patch\n*** Update File: src/a.ts\n@@\n ctx\n-old\n+new\n*** Add File: src/b.ts\n+x\n*** End Patch";
    let line = json!({ "timestamp": "2026-10-29T10:00:00Z", "type": "response_item", "payload": { "type": "custom_tool_call", "name": "apply_patch", "call_id": "c1", "input": patch } });
    let edits: Vec<TimelineEvent> = parse_timeline(LineAgent::Codex, &lines(&[line]))
        .into_iter()
        .filter(|e| e.is_kind(TimelineKind::Edit))
        .collect();
    assert_eq!(
        edits
            .iter()
            .map(|e| e.path.clone().unwrap_or_default())
            .collect::<Vec<_>>(),
        vec!["src/a.ts", "src/b.ts"]
    );
    assert_eq!(
        edits[0]
            .change
            .as_ref()
            .map(|c| c.pieces.clone())
            .map(|p| p[0].text.clone()),
        Some("new".to_string())
    );
    assert_eq!(
        edits[1]
            .change
            .as_ref()
            .map(|c| (c.whole, c.pieces[0].text.clone())),
        Some((true, "x".to_string()))
    );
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

#[test]
fn keeps_the_codex_conversation_source_chosen_from_the_first_piece() {
    let mut parser = create_line_parser(LineAgent::Codex);
    parser.feed(&lines(&[json!({ "type": "event_msg", "timestamp": stamp(0), "payload": { "type": "user_message", "message": "Hi" } })]));
    parser.feed(&lines(&[json!({ "type": "response_item", "timestamp": stamp(1), "payload": { "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": "dup" }] } })]));
    assert_eq!(kinds(&parser.events()), vec![TimelineKind::Prompt]);
}
