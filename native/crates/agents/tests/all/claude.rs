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
