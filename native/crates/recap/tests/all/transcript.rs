//! Ported from tests/unit/transcript.test.ts: tool arguments, session parsing, turns and cutting a transcript.

use crate::common::{stamp, tool};
use dawsha_recap::transcript::{cut_transcript, Entry};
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
