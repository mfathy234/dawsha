use dawsha_chat::{transcript, Turn};

#[test]
fn removes_harness_markup_and_keeps_arabic_text() {
    let input = r#"{"type":"user","message":{"content":"مرحبا <system-reminder>hidden</system-reminder> بالعالم"}}"#;
    assert_eq!(
        transcript::parse("claude", input),
        vec![Turn {
            role: "user".into(),
            text: "مرحبا بالعالم".into()
        }]
    );
}

#[test]
fn codex_event_and_item_twins_are_returned_once_but_repeated_text_is_kept() {
    let input = r#"{"type":"event_msg","payload":{"type":"user_message","message":"مرحبا"}}
{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"text":"مرحبا"}]}}}
{"type":"event_msg","payload":{"type":"user_message","message":"مرحبا"}}"#;
    let turns = transcript::parse("codex", input);
    assert_eq!(turns.len(), 2);
    assert!(turns.iter().all(|turn| turn.text == "مرحبا"));
}
