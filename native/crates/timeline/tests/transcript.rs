//! Tests for the shared transcript helpers: text cleanup, timestamps, Codex tool calls, and Codex output reading.

use dawsha_timeline::outcome::codex_output;
use dawsha_timeline::transcript::{
    block_text, clean_text, codex_tool, flat, is_prompt, parse_json, parse_time, strip_ansi,
};
use serde_json::{json, Value};

#[test]
fn flat_collapses_whitespace_and_shortens_with_an_ellipsis() {
    assert_eq!(flat("a  b\n c", 10), "a b c");
    assert_eq!(flat("abcdef", 4), "abc…");
    assert_eq!(flat("abc", 4), "abc");
}

#[test]
fn flat_counts_arabic_text_by_characters_without_splitting_one() {
    assert_eq!(flat("مرحبا بالعالم", 5), "مرحب…");
}

#[test]
fn strip_ansi_removes_colour_codes_and_keeps_line_breaks_as_lf() {
    assert_eq!(strip_ansi("\u{1b}[31mred\u{1b}[0m\r\nnext"), "red\nnext");
    assert_eq!(clean_text("plain \u{9b} text"), "plain  text");
}

#[test]
fn parses_iso_timestamps_and_rejects_others() {
    assert_eq!(
        parse_time("2026-10-08T09:00:00.000Z"),
        Some(1_791_450_000_000)
    );
    assert_eq!(parse_time("2026-10-08T09:00:00"), Some(1_791_450_000_000));
    assert_eq!(parse_time("not a time"), None);
}

#[test]
fn block_text_takes_string_content_or_the_listed_text_parts() {
    assert_eq!(block_text(&json!("hello"), &["text"]), "hello");
    let parts =
        json!([{ "type": "text", "text": "a" }, { "type": "image", "text": "b" }, { "text": "c" }]);
    assert_eq!(block_text(&parts, &["text"]), "ac");
    assert_eq!(block_text(&Value::Null, &["text"]), "");
}

#[test]
fn a_prompt_is_text_that_does_not_start_with_a_tag() {
    assert!(is_prompt("fix it"));
    assert!(!is_prompt("   "));
    assert!(!is_prompt("<system-reminder>x</system-reminder>"));
}

#[test]
fn reads_a_codex_tool_call_with_its_json_arguments_and_a_local_shell_call() {
    let call = codex_tool(
        &json!({ "type": "function_call", "name": "shell", "arguments": "{\"command\":\"ls\"}" }),
    )
    .map(|c| (c.name, c.input));
    assert_eq!(
        call,
        Some(("shell".to_string(), json!({ "command": "ls" })))
    );
    let local = codex_tool(&json!({ "type": "local_shell_call", "action": { "command": ["ls"] } }))
        .map(|c| c.name);
    assert_eq!(local, Some("shell".to_string()));
    assert_eq!(codex_tool(&json!({ "type": "message" })), None);
}

#[test]
fn parse_json_returns_json_text_parsed_and_other_text_as_it_is() {
    assert_eq!(parse_json(&json!("{\"a\":1}")), json!({ "a": 1 }));
    assert_eq!(parse_json(&json!("done")), json!("done"));
}

#[test]
fn codex_output_reads_a_json_object_with_its_exit_code() {
    let out = codex_output(
        &json!({ "output": "boom", "metadata": { "exit_code": 2 } })
            .to_string()
            .into(),
    );
    assert_eq!(
        (out.output.as_str(), out.failed, out.exit_code),
        ("boom", true, Some(2))
    );
    let ok = codex_output(&json!("Exit code: 0\nOutput:\nall good").clone());
    assert_eq!((ok.failed, ok.exit_code), (false, Some(0)));
}

#[test]
fn codex_output_flags_failure_text_even_without_an_exit_code() {
    let out = codex_output(&json!("error: could not write the file"));
    assert!(out.failed);
    assert_eq!(out.exit_code, None);
}
