//! Ported from tests/unit/transcript.test.ts: tool arguments, session parsing, turns and cutting a transcript.

mod common;

use common::{doc, stamp, tool};
use dawsha_recap::transcript::{cut_transcript, group_turns, Entry, TOOL_ARG_MAX};
use dawsha_recap::transcript_parse::{parse_claude_session, parse_codex_session, tool_arg};
use serde_json::{json, Value};

const ESC: char = '\u{1b}';
const BEL: char = '\u{7}';

fn lines(records: &[Value]) -> String {
    records
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

fn claude_text() -> String {
    lines(&[
        json!({"type": "user", "timestamp": "2026-10-08T09:12:00.000Z", "message": {"content": "Add a dark mode toggle"}}),
        json!({"type": "user", "isMeta": true, "message": {"content": "meta note"}}),
        json!({"type": "user", "message": {"content": "<command-name>/clear</command-name>"}}),
        json!({
            "type": "assistant",
            "timestamp": "2026-10-08T09:12:05.000Z",
            "message": {
                "model": "claude-opus-5-5",
                "content": [
                    {"type": "text", "text": "Looking at the settings page."},
                    {"type": "tool_use", "name": "Read", "input": {"file_path": "src/settings.ts"}}
                ]
            }
        }),
        json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": "file body", "tool_use_id": "a"}]}}),
        json!({
            "type": "assistant",
            "timestamp": "2026-10-08T09:30:00.000Z",
            "message": {"content": [
                {"type": "text", "text": "Done."},
                {"type": "tool_use", "name": "Bash", "input": {"command": "npm test"}}
            ]}
        }),
        json!({"type": "assistant", "isSidechain": true, "message": {"content": [{"type": "text", "text": "sub agent chatter"}]}}),
        json!({"type": "ai-title", "aiTitle": "Add dark mode toggle"}),
    ])
}

#[test]
fn tool_arguments_pick_the_most_telling_field_and_flatten_whitespace() {
    assert_eq!(
        tool_arg(Some(&json!({"command": "npm   test\n--run"}))),
        "npm test --run"
    );
    assert_eq!(
        tool_arg(Some(&json!({"file_path": "a.ts", "content": "x"}))),
        "a.ts"
    );
    assert_eq!(
        tool_arg(Some(&json!({"command": ["git", "status"]}))),
        "git status"
    );
}

#[test]
fn tool_arguments_fall_back_to_compact_json_a_plain_string_or_nothing() {
    assert_eq!(tool_arg(Some(&json!({"todos": [1]}))), r#"{"todos":[1]}"#);
    assert_eq!(tool_arg(Some(&json!("echo hi"))), "echo hi");
    assert_eq!(tool_arg(Some(&json!({}))), "");
    assert_eq!(tool_arg(None), "");
}

#[test]
fn long_tool_arguments_end_in_an_ellipsis() {
    let out = tool_arg(Some(&json!({"command": "x".repeat(500)})));
    assert_eq!(out.chars().count(), TOOL_ARG_MAX);
    assert!(out.ends_with('…'));
}

#[test]
fn tool_arguments_strip_ansi_and_control_characters() {
    let input = json!({"command": format!("{ESC}[31mred{ESC}[0m{BEL} text")});
    assert_eq!(tool_arg(Some(&input)), "red text");
}

#[test]
fn claude_session_keeps_prompts_replies_and_tool_calls_in_order() {
    let parsed = parse_claude_session(&claude_text());
    assert_eq!(
        parsed.entries,
        vec![
            Entry::User("Add a dark mode toggle".into()),
            Entry::Assistant("Looking at the settings page.".into()),
            tool("Read", "src/settings.ts"),
            Entry::Assistant("Done.".into()),
            tool("Bash", "npm test"),
        ]
    );
}

#[test]
fn claude_session_reads_title_model_and_time_span() {
    let parsed = parse_claude_session(&claude_text());
    assert_eq!(parsed.title.as_deref(), Some("Add dark mode toggle"));
    assert_eq!(parsed.model.as_deref(), Some("claude-opus-5-5"));
    assert_eq!(parsed.started_at, Some(stamp("2026-10-08T09:12:00.000Z")));
    assert_eq!(parsed.ended_at, Some(stamp("2026-10-08T09:30:00.000Z")));
}

#[test]
fn claude_session_prefers_a_custom_title_and_survives_garbage() {
    let text = format!(
        "not json\n{{broken\n{}",
        lines(&[
            json!({"type": "ai-title", "aiTitle": "auto"}),
            json!({"type": "custom-title", "customTitle": "Mine"}),
        ])
    );
    assert_eq!(parse_claude_session(&text).title.as_deref(), Some("Mine"));
    assert!(parse_claude_session("").entries.is_empty());
}

#[test]
fn claude_session_strips_ansi_from_message_text() {
    let text = lines(&[
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": format!("{ESC}[1mbold{ESC}[0m")}]}}),
    ]);
    assert_eq!(
        parse_claude_session(&text).entries,
        vec![Entry::Assistant("bold".into())]
    );
}

#[test]
fn codex_session_uses_event_messages_for_text_and_response_items_for_tools() {
    let text = lines(&[
        json!({"type": "session_meta", "payload": {"id": "x", "cwd": "C:\\w", "timestamp": "2026-10-08T12:00:00.000Z"}}),
        json!({"type": "turn_context", "payload": {"model": "gpt-5-codex"}}),
        json!({"type": "event_msg", "payload": {"type": "user_message", "message": "Fix the flaky login test"}}),
        json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Fix the flaky login test"}]}}),
        json!({"type": "response_item", "payload": {"type": "function_call", "name": "exec_command", "arguments": "{\"cmd\":\"npm test\"}"}}),
        json!({"type": "response_item", "payload": {"type": "function_call_output", "output": "ok"}}),
        json!({"type": "response_item", "payload": {"type": "local_shell_call", "action": {"command": ["git", "diff"]}}}),
        json!({"type": "response_item", "payload": {"type": "custom_tool_call", "name": "apply_patch", "input": "*** Begin Patch\n*** Update File: a.ts"}}),
        json!({"type": "event_msg", "payload": {"type": "agent_message", "message": "Fixed."}}),
    ]);
    let parsed = parse_codex_session(&text);
    assert_eq!(
        parsed.entries,
        vec![
            Entry::User("Fix the flaky login test".into()),
            tool("exec_command", "npm test"),
            tool("shell", "git diff"),
            tool("apply_patch", "*** Begin Patch *** Update File: a.ts"),
            Entry::Assistant("Fixed.".into()),
        ]
    );
    assert_eq!(parsed.model.as_deref(), Some("gpt-5-codex"));
    assert_eq!(parsed.started_at, Some(stamp("2026-10-08T12:00:00.000Z")));
}

#[test]
fn codex_session_falls_back_to_response_messages_and_skips_injected_context() {
    let text = lines(&[
        json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "<environment_context>cwd</environment_context>"}]}}),
        json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Hello"}]}}),
        json!({"type": "response_item", "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "Hi"}]}}),
        json!({"type": "response_item", "payload": {"type": "function_call", "name": "shell", "arguments": "not json"}}),
    ]);
    assert_eq!(
        parse_codex_session(&text).entries,
        vec![
            Entry::User("Hello".into()),
            Entry::Assistant("Hi".into()),
            tool("shell", "not json"),
        ]
    );
}

#[test]
fn turns_merge_consecutive_entries_of_one_speaker_and_keep_tools_with_the_assistant() {
    let turns = group_turns(&doc().entries);
    let shape: Vec<(bool, usize)> = turns
        .iter()
        .map(|turn| (turn.items.len() == 1, turn.items.len()))
        .collect();
    assert_eq!(shape, vec![(true, 1), (false, 2)]);
}

#[test]
fn cutting_before_a_message_keeps_what_was_said_before_it() {
    let entries = vec![
        Entry::User("first".into()),
        Entry::Assistant("reply".into()),
        Entry::User("again".into()),
        tool("Read", "a.ts"),
        Entry::User("again".into()),
        Entry::Assistant("last".into()),
    ];
    assert_eq!(
        cut_transcript(&entries, "again", 0),
        Some(entries[..4].to_vec())
    );
    assert_eq!(
        cut_transcript(&entries, "  again  ", 1),
        Some(entries[..2].to_vec())
    );
    assert_eq!(cut_transcript(&entries, "again", 2), None);
    assert_eq!(cut_transcript(&entries, "missing", 0), None);
    assert_eq!(cut_transcript(&entries[..1], "first", 0), Some(Vec::new()));
}
