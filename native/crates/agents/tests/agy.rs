use dawsha_agents::agy::{parse_history, title};

#[test]
fn history_keeps_first_display_and_last_timestamp_per_valid_conversation() {
    let history = concat!(
        "{\"conversationId\":\"abc-1\",\"workspace\":\"C:\\\\Work\",\"display\":\"  مرحبًا\\n عالم  \",\"timestamp\":10}\n",
        "{\"conversationId\":\"abc-1\",\"workspace\":\"C:\\\\Work\",\"display\":\"ignored\",\"timestamp\":20}\n",
        "{\"conversationId\":\"bad/id\",\"workspace\":\"C:\\\\Work\"}\n",
        "not json\n",
        "{\"conversationId\":\"\",\"workspace\":\"C:\\\\Work\"}\n"
    );
    let entries = parse_history(history);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].conversation_id, "abc-1");
    assert_eq!(entries[0].display, "  مرحبًا\n عالم  ");
    assert_eq!(entries[0].timestamp, 20.0);
}

#[test]
fn title_collapses_whitespace_truncates_by_characters_and_has_fallback() {
    assert_eq!(title("  عنوان\n جلسة  "), "عنوان جلسة");
    assert_eq!(title(" \t "), "Antigravity session");
    assert_eq!(title(&"界".repeat(90)).chars().count(), 80);
}

#[test]
fn history_handles_empty_input_and_invalid_lines() {
    assert!(parse_history("").is_empty());
    assert!(parse_history("[]\nnull\n{}").is_empty());
}
