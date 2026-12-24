use dawsha_recordings::format::{is_recording_id, safe_file_name, RecordingMeta};

#[test]
fn ids_that_could_escape_the_folder_are_rejected() {
    for bad in [
        "../x",
        "2026-10-15/../../x",
        "2026-10-15/a/b",
        "/etc/passwd",
        "2026-10-15\\a",
        "",
        "2026-10-15/",
        "2026-1-15/a",
    ] {
        assert!(!is_recording_id(bad), "{bad} should be rejected");
    }
    let long = format!("2026-10-15/{}", "a".repeat(121));
    assert!(!is_recording_id(&long));
    assert!(is_recording_id(&format!("2026-10-15/{}", "a".repeat(120))));
}

#[test]
fn file_names_keep_safe_characters_and_fall_back_to_terminal() {
    assert_eq!(safe_file_name(""), "terminal");
    assert_eq!(safe_file_name("a.b-c_d"), "a.b-c_d");
    assert_eq!(safe_file_name("مشروع-a"), "_____-a");
    assert_eq!(safe_file_name(&"x".repeat(200)).len(), 80);
}

#[test]
fn sidecar_reads_null_and_unknown_values_the_way_dawsha_1_does() {
    let text = r#"{"terminalId":"t","startedAt":42,"agent":"gemini","endReason":"other","cols":"wide","endedAt":null}"#;
    let meta = RecordingMeta::from_json(text, "2026-10-15/t-2a").expect("readable");
    assert_eq!(meta.id, "2026-10-15/t-2a");
    assert_eq!(meta.project_id, None);
    assert_eq!(meta.project_name, "");
    assert_eq!(meta.agent, "shell");
    assert_eq!(meta.end_reason, None);
    assert_eq!(meta.ended_at, None);
    assert_eq!((meta.cols, meta.rows), (80, 24));
}
