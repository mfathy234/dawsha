use dawsha_chat::transcript;

#[test]
fn codex_event_and_item_twins_are_returned_once_but_repeated_text_is_kept() {
    let input = r#"{"type":"event_msg","payload":{"type":"user_message","message":"مرحبا"}}
{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"text":"مرحبا"}]}}}
{"type":"event_msg","payload":{"type":"user_message","message":"مرحبا"}}"#;
    let turns = transcript::parse("codex", input);
    assert_eq!(turns.len(), 2);
    assert!(turns.iter().all(|turn| turn.text == "مرحبا"));
}

#[test]
fn a_pasted_message_shows_as_it_was_sent() {
    let input = r#"{"type":"user","message":{"content":"look at this\n\n<pasted_content id=\"9d1d\">\nline one\nline two\n</pasted_content id=\"9d1d\">\n"}}
{"type":"user","message":{"content":"\n\n<pasted_content id=\"aee1\">\n[Dawsha relay] You are the active agent again.\n</pasted_content id=\"aee1\">\n"}}"#;
    let turns = transcript::parse("claude", input);
    let texts: Vec<&str> = turns.iter().map(|turn| turn.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "look at this\n\nline one\nline two",
            "[Dawsha relay] You are the active agent again."
        ]
    );
}
