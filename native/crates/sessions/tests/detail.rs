use dawsha_agents::scan::Agent;
use dawsha_sessions::codex_detail::codex_detail;
use dawsha_sessions::detail::{claude_detail, model_label};
use serde_json::{json, Value};

fn lines(records: &[Value]) -> String {
    records.iter().map(|r| format!("{r}\n")).collect()
}

#[test]
fn claude_detail_reads_first_prompt_last_reply_model_start_and_count() {
    let text = lines(&[
        json!({"type": "user", "timestamp": "2026-10-08T09:12:00.000Z", "message": {"role": "user", "content": "Add a dark mode toggle"}}),
        json!({"type": "user", "isMeta": true, "message": {"content": "caveat"}}),
        json!({"type": "assistant", "message": {"model": "claude-opus-5-5", "content": [{"type": "text", "text": "First reply"}]}}),
        json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": "x"}]}}),
        json!({"type": "assistant", "message": {"model": "claude-opus-5-5", "content": [{"type": "tool_use", "name": "Edit"}]}}),
        json!({"type": "assistant", "message": {"model": "claude-opus-5-5", "content": [{"type": "text", "text": "The toggle   now lives\nin Settings."}]}}),
    ]);
    let detail = claude_detail(&text, 1.0);
    assert_eq!(
        detail.first_prompt.as_deref(),
        Some("Add a dark mode toggle")
    );
    assert_eq!(
        detail.last_assistant.as_deref(),
        Some("The toggle now lives in Settings.")
    );
    assert_eq!(detail.model.as_deref(), Some("claude-opus-5-5"));
    assert_eq!(detail.started_at, Some(1_791_450_720_000));
    assert_eq!(detail.messages, 3);
}

#[test]
fn claude_detail_scales_the_count_for_sampled_files_and_survives_garbage() {
    let text = format!(
        "{}\nnot json\n{{\"type\":\"assis",
        lines(&[json!({"type": "user", "message": {"content": "hi"}})])
    );
    assert_eq!(claude_detail(&text, 10.0).messages, 10);
    assert_eq!(claude_detail("", 1.0).messages, 0);
}

#[test]
fn claude_detail_skips_command_lines_as_prompts() {
    let text = lines(&[
        json!({"type": "user", "message": {"content": "<command-name>/clear</command-name>"}}),
    ]);
    assert_eq!(claude_detail(&text, 1.0).first_prompt, None);
}

#[test]
fn codex_detail_keeps_the_full_first_real_message_when_asked_for_titles() {
    let prompt = "Please fix the login problem and add regression tests. ".repeat(200);
    let text = lines(&[
        json!({"type": "event_msg", "payload": {"type": "user_message", "message": prompt}}),
    ]);
    assert_eq!(
        codex_detail(&text, 1.0, true).first_prompt.as_deref(),
        Some(prompt.trim())
    );
}

#[test]
fn codex_detail_prefers_event_messages_and_reads_the_model_from_the_turn_context() {
    let text = lines(&[
        json!({"type": "session_meta", "payload": {"id": "i", "cwd": "C:\\x", "timestamp": "2026-10-08T12:00:00.000Z"}}),
        json!({"type": "turn_context", "payload": {"model": "gpt-5.6-sol"}}),
        json!({"type": "event_msg", "payload": {"type": "user_message", "message": "Fix the flaky login test"}}),
        json!({"type": "event_msg", "payload": {"type": "agent_message", "message": "Replacing the sleep."}}),
        json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "ignored duplicate"}]}}),
    ]);
    let detail = codex_detail(&text, 1.0, false);
    assert_eq!(detail.started_at, Some(1_791_460_800_000));
    assert_eq!(detail.model.as_deref(), Some("gpt-5.6-sol"));
    assert_eq!(
        detail.first_prompt.as_deref(),
        Some("Fix the flaky login test")
    );
    assert_eq!(
        detail.last_assistant.as_deref(),
        Some("Replacing the sleep.")
    );
    assert_eq!(detail.messages, 2);
}

#[test]
fn codex_detail_falls_back_to_response_items_and_skips_environment_context() {
    let text = lines(&[
        json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "<environment_context>x</environment_context>"}]}}),
        json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Update dependencies"}]}}),
        json!({"type": "response_item", "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "Done."}]}}),
    ]);
    let detail = codex_detail(&text, 1.0, false);
    assert_eq!(detail.first_prompt.as_deref(), Some("Update dependencies"));
    assert_eq!(detail.last_assistant.as_deref(), Some("Done."));
    assert_eq!(detail.messages, 2);
}

#[test]
fn model_label_shortens_claude_families_and_leaves_other_models_alone() {
    assert_eq!(
        model_label(Agent::Claude, Some("claude-opus-5-5")).as_deref(),
        Some("Opus")
    );
    assert_eq!(
        model_label(Agent::Claude, Some("something-else")).as_deref(),
        Some("something-else")
    );
    assert_eq!(
        model_label(Agent::Codex, Some("gpt-5.6-sol")).as_deref(),
        Some("gpt-5.6-sol")
    );
    assert_eq!(model_label(Agent::Codex, None), None);
}
