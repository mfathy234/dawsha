use dawsha_agents::claude::{session_id, title_info};

fn user_line(content: &str) -> String {
    serde_json::json!({"type": "user", "message": {"content": content}}).to_string()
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
        user_line("# AGENTS.md instructions\n\n<INSTRUCTIONS>\n# Rules\n</INSTRUCTIONS>"),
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
