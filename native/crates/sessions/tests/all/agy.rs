use dawsha_sessions::agy_detail::{agy_detail, agy_user_text};
use serde_json::{json, Value};

fn lines(records: &[Value]) -> String {
    records.iter().map(|r| format!("{r}\n")).collect()
}

#[test]
fn agy_user_text_strips_the_request_wrapper_and_metadata() {
    assert_eq!(
        agy_user_text(
            "<USER_REQUEST>\nhello\n</USER_REQUEST><ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>"
        ),
        "hello"
    );
    assert_eq!(
        agy_user_text("plain<USER_SETTINGS_CHANGE>x</USER_SETTINGS_CHANGE>"),
        "plain"
    );
}

#[test]
fn agy_detail_reads_the_typed_request_the_answer_and_the_model() {
    let text = lines(&[
        json!({"type": "USER_INPUT", "source": "USER_EXPLICIT", "created_at": "2026-12-17T10:00:00.000Z", "content": "<USER_REQUEST>Fix tests</USER_REQUEST><ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>"}),
        json!({"type": "PLANNER_RESPONSE", "model": "gemini-x", "created_at": "2026-12-17T10:00:05.000Z", "content": "", "tool_calls": [{"name": "run", "args": {}}]}),
        json!({"type": "PLANNER_RESPONSE", "model": "gemini-x", "created_at": "2026-12-17T10:00:09.000Z", "content": "Sure."}),
    ]);
    let detail = agy_detail(&text, 1.0);
    assert_eq!(detail.first_prompt.as_deref(), Some("Fix tests"));
    assert_eq!(detail.last_assistant.as_deref(), Some("Sure."));
    assert_eq!(detail.model.as_deref(), Some("gemini-x"));
    assert_eq!(detail.started_at, Some(1797501600000));
    assert_eq!(detail.messages, 2);
}
