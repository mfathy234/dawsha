use dawsha_chat::{transcript, Turn};

#[test]
fn removes_harness_markup_and_keeps_arabic_text() {
    let input = r#"{"type":"user","message":{"content":"مرحبا <system-reminder>hidden</system-reminder> بالعالم"}}"#;
    assert_eq!(
        transcript::parse("claude", input),
        vec![Turn {
            role: "user".into(),
            text: "مرحبا بالعالم".into(),
            image_data: Vec::new(),
            image_paths: Vec::new(),
            image_errors: Vec::new(),
            ..Turn::default()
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

#[test]
fn claude_inline_images_are_kept_with_their_user_turn() {
    let input = r#"{"type":"user","message":{"content":[{"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/6S8AAAAASUVORK5CYII="}}]}}"#;
    let turns = transcript::parse("claude", input);
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].role, "user");
    assert_eq!(turns[0].image_data.len(), 1);
    assert_eq!(
        &turns[0].image_data[0][..8],
        &[137, 80, 78, 71, 13, 10, 26, 10]
    );
}

#[test]
fn codex_image_content_attaches_to_its_user_turn() {
    let input = r#"{"type":"event_msg","payload":{"type":"user_message","message":"Look"}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_image","image_url":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/6S8AAAAASUVORK5CYII="}]}}"#;
    let turns = transcript::parse("codex", input);
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].text, "Look");
    assert_eq!(turns[0].image_data.len(), 1);
}

#[test]
fn codex_image_view_records_keep_the_named_file_for_the_chat_reader() {
    let input = r#"{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"ImageView","path":"C:\\images\\screen shot.png"}}}"#;
    let turns = transcript::parse("codex", input);
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].role, "tool");
    assert_eq!(turns[0].image_paths.len(), 1);
    assert_eq!(
        turns[0].image_paths[0].to_string_lossy(),
        r"C:\images\screen shot.png"
    );
}
