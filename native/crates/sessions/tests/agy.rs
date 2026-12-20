use dawsha_agents::agy::parse_history;
use dawsha_agents::scan::Agent;
use dawsha_sessions::agy_detail::{agy_detail, agy_user_text};
use dawsha_sessions::resume::matches_query;
use dawsha_sessions::ResumeSession;
use serde_json::{json, Value};

fn lines(records: &[Value]) -> String {
    records.iter().map(|r| format!("{r}\n")).collect()
}

fn session(title: &str) -> ResumeSession {
    ResumeSession {
        agent: Agent::Claude,
        id: "s".into(),
        title: title.into(),
        project_id: "p".into(),
        modified_at: 0,
        started_at: 0,
        last_activity_at: 0,
        active_spans: None,
        work_branch: None,
        message_count: 0,
        model: None,
        first_prompt: Some("persist the choice in local storage".into()),
        last_assistant: None,
        match_excerpt: None,
        name_source: None,
    }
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
fn agy_history_keeps_only_lines_that_carry_a_conversation_id() {
    let history = lines(&[
        json!({"display": "first", "timestamp": 1}),
        json!({"display": "first", "timestamp": 2, "workspace": "/w", "conversationId": "abc-1"}),
        json!({"display": "later", "timestamp": 3, "workspace": "/w", "conversationId": "abc-1"}),
    ]);
    let entries = parse_history(&history);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].conversation_id, "abc-1");
    assert_eq!(entries[0].workspace, "/w");
    assert_eq!(entries[0].display, "first");
    assert_eq!(entries[0].timestamp, 3.0);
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

#[test]
fn matches_query_needs_every_word_in_one_of_the_fields() {
    let s = session("Dark mode");
    assert!(matches_query(&s, "acme-web", ""));
    assert!(matches_query(&s, "acme-web", "dark acme"));
    assert!(matches_query(&s, "acme-web", "claude storage"));
    assert!(!matches_query(&s, "acme-web", "dark billing"));
}
