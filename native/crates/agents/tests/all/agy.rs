use dawsha_agents::agy::parse_history;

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
