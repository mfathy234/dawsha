use dawsha_agents::claude::{project_slug, session_id, session_title};

fn user(text: &str) -> String {
    serde_json::json!({"type": "user", "message": {"role": "user", "content": text}}).to_string()
}

#[test]
fn folders_map_to_claude_slugs() {
    assert_eq!(
        project_slug("C:\\Users\\me\\Work\\dawsha"),
        "C--Users-me-Work-dawsha"
    );
    assert_eq!(project_slug("C:\\a b\\مشروع"), "C--a-b------");
}

#[test]
fn session_files_are_recognised() {
    assert_eq!(
        session_id("0ebff30d-ff15-418b-beda-7585f6302a70.jsonl").as_deref(),
        Some("0ebff30d-ff15-418b-beda-7585f6302a70")
    );
    assert_eq!(
        session_id("0EBFF30D-FF15-418B-BEDA-7585F6302A70.jsonl").as_deref(),
        Some("0EBFF30D-FF15-418B-BEDA-7585F6302A70")
    );
    assert_eq!(
        session_id("0ebff30d-ff15-418b-beda-7585f6302a70.json"),
        None
    );
    assert_eq!(
        session_id("x0ebff30d-ff15-418b-beda-7585f6302a70.jsonl"),
        None
    );
    assert_eq!(
        session_id("0ebff30d-ff15-418b-beda-7585f6302a7z.jsonl"),
        None
    );
    assert_eq!(session_id("memory.jsonl"), None);
}

#[test]
fn the_first_real_prompt_is_the_title() {
    let head = [
        "{\"type\":\"summary\"}".to_string(),
        user("<command-name>/clear</command-name>"),
        serde_json::json!({"type": "user", "isMeta": true, "message": {"content": "meta"}})
            .to_string(),
        user("Caveat: the messages below were generated"),
        user("  fix   the\nlogin   page  "),
        user("second prompt"),
    ]
    .join("\n");
    assert_eq!(
        session_title(&head, "").as_deref(),
        Some("fix the login page")
    );
}

#[test]
fn array_content_uses_its_first_text_block() {
    let line = serde_json::json!({"type": "user", "message": {"content": [{"type": "image"}, {"type": "text", "text": "describe this"}]}}).to_string();
    assert_eq!(session_title(&line, "").as_deref(), Some("describe this"));
}

#[test]
fn custom_titles_beat_ai_titles_beat_prompts_and_the_last_one_wins() {
    let head = [
        user("a prompt"),
        "{\"type\":\"ai-title\",\"aiTitle\":\"First AI title\"}".into(),
    ]
    .join("\n");
    let tail = "partial line without start\n{\"type\":\"ai-title\",\"aiTitle\":\"Later AI title\"}";
    assert_eq!(
        session_title(&head, tail).as_deref(),
        Some("Later AI title")
    );
    let tail = format!("{tail}\n{{\"type\":\"custom-title\",\"customTitle\":\"  Mine  \"}}");
    assert_eq!(session_title(&head, &tail).as_deref(), Some("Mine"));
}

#[test]
fn prompts_only_count_from_the_head() {
    assert_eq!(session_title("", &user("in the tail")), None);
    assert_eq!(session_title("not json\n{broken", ""), None);
}

#[test]
fn long_titles_are_cut_at_eighty_characters() {
    let long = "ب".repeat(100);
    let title = session_title(&user(&long), "").expect("title");
    assert_eq!(title.chars().count(), 80);
    assert!(title.ends_with('…'));
}

#[test]
fn an_empty_custom_title_falls_back_to_the_next_name() {
    let head = [
        user("the prompt"),
        "{\"type\":\"custom-title\",\"customTitle\":\"   \"}".into(),
    ]
    .join("\n");
    assert_eq!(session_title(&head, "").as_deref(), Some("the prompt"));
    let head = format!("{head}\n{{\"type\":\"ai-title\",\"aiTitle\":\"AI name\"}}");
    assert_eq!(session_title(&head, "").as_deref(), Some("AI name"));
}
