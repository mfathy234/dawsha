use dawsha_agents::claude::{session_id, session_title, title_info};

fn user_line(content: &str) -> String {
    serde_json::json!({"type": "user", "message": {"content": content}}).to_string()
}

fn line(value: serde_json::Value) -> String {
    value.to_string()
}

#[test]
fn project_file_names_accept_only_session_jsonl() {
    assert_eq!(
        session_id("d55beb28-3eec-4124-9eb8-ac707de4748f.jsonl").as_deref(),
        Some("d55beb28-3eec-4124-9eb8-ac707de4748f")
    );
    assert_eq!(session_id("d55beb28-3eec-4124-9eb8-ac707de4748f"), None);
    assert_eq!(session_id("notes.jsonl"), None);
}

#[test]
fn title_info_skips_injected_instructions_and_keeps_automatic_labels() {
    let head = [
        user_line("# AGENTS.md instructions for C:\\work"),
        user_line(
            "This session is being continued from a previous conversation that ran out of context.",
        ),
        user_line("Please fix login"),
    ]
    .join("\n");
    assert_eq!(
        title_info(&head, "").first_prompt.as_deref(),
        Some("Please fix login")
    );
    let summary = user_line(
        "Below is a conversation log from a Claude Code coding session. Create a summary.",
    );
    assert_eq!(
        title_info(&summary, "").first_prompt.as_deref(),
        Some("Automatic summary of an earlier session")
    );
}

#[test]
fn title_info_keeps_the_prompt_and_the_name_source_apart_without_truncating_names() {
    let prompt =
        "Please fix the invoice report and check every edge case in the exported file. ".repeat(3);
    let manual = "An explicit title with more than eighty characters that the owner deliberately chose for this session";
    let custom = line(serde_json::json!({"type": "custom-title", "customTitle": manual}));
    let info = title_info(&user_line(&prompt), &custom);
    assert_eq!(info.name.as_deref(), Some(manual));
    assert_eq!(info.name_source, Some("user"));
    assert_eq!(info.first_prompt.as_deref(), Some(prompt.trim()));

    let generated = line(serde_json::json!({"type": "ai-title", "aiTitle": "Invoice report"}));
    let info = title_info(&user_line(&prompt), &generated);
    assert_eq!(info.name.as_deref(), Some("Invoice report"));
    assert_eq!(info.name_source, Some("ai"));

    let info = title_info(&user_line(&prompt), "");
    assert_eq!(info.name_source, Some("prompt"));
    assert_eq!(info.first_prompt.as_deref(), Some(prompt.trim()));
}

#[test]
fn title_info_prefers_a_custom_title_then_the_generated_one() {
    let head = [
        line(serde_json::json!({"type": "ai-title", "aiTitle": "Generated"})),
        user_line("hello there"),
    ]
    .join("\n");
    assert_eq!(session_title(&head, "").as_deref(), Some("Generated"));
    let tail = line(serde_json::json!({"type": "custom-title", "customTitle": "Renamed by user"}));
    assert_eq!(
        session_title(&head, &tail).as_deref(),
        Some("Renamed by user")
    );
}

#[test]
fn title_falls_back_to_the_first_real_prompt_and_skips_meta_and_commands() {
    let head = [
        user_line("<command-name>/clear</command-name>"),
        line(serde_json::json!({"type": "user", "isMeta": true, "message": {"content": "caveat text"}})),
        line(serde_json::json!({"type": "user", "message": {"content": [{"type": "text", "text": "  Fix the   invoice\nreport  "}]}})),
    ]
    .join("\n");
    assert_eq!(
        session_title(&head, "").as_deref(),
        Some("Fix the invoice report")
    );
}

#[test]
fn title_truncates_long_prompts_and_tolerates_cut_off_lines() {
    let long = "x".repeat(200);
    let title = session_title(
        &format!("{}\n{{\"type\":\"user\",\"mess", user_line(&long)),
        "",
    )
    .unwrap_or_default();
    assert_eq!(title.chars().count(), 80);
    assert!(title.ends_with('…'));
    assert_eq!(session_title("", ""), None);
    assert_eq!(session_title("garbage\n{", "more garbage"), None);
}
