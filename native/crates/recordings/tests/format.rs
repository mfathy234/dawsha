use dawsha_recordings::format::{
    date_folder, is_day_folder, is_recording_id, recording_id, safe_file_name, to_base36,
    RecordingMeta,
};
use time::{Date, Month, PrimitiveDateTime, Time, UtcOffset};

fn local_ms(y: i32, mo: u8, d: u8, h: u8, mi: u8, s: u8) -> i64 {
    let date = Date::from_calendar_date(y, Month::try_from(mo).expect("month"), d).expect("date");
    let time = Time::from_hms(h, mi, s).expect("time");
    let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
    let seconds = PrimitiveDateTime::new(date, time)
        .assume_offset(offset)
        .unix_timestamp();
    seconds * 1000
}

#[test]
fn recording_id_is_dated_in_local_time_and_file_safe() {
    let when = local_ms(2026, 10, 15, 14, 2, 3);
    assert_eq!(date_folder(when), "2026-10-15");
    let id = recording_id("term/1:x", when);
    assert!(id.starts_with("2026-10-15/term_1_x-"), "{id}");
    assert!(is_recording_id(&id));
}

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
fn day_folders_are_exactly_yyyy_mm_dd() {
    assert!(is_day_folder("2026-10-15"));
    assert!(!is_day_folder("2026-1-15"));
    assert!(!is_day_folder("abcd-ef-gh"));
    assert!(!is_day_folder("2026-10-15 "));
}

#[test]
fn file_names_keep_safe_characters_and_fall_back_to_terminal() {
    assert_eq!(safe_file_name(""), "terminal");
    assert_eq!(safe_file_name("a.b-c_d"), "a.b-c_d");
    assert_eq!(safe_file_name("مشروع-a"), "_____-a");
    assert_eq!(safe_file_name(&"x".repeat(200)).len(), 80);
}

#[test]
fn base36_matches_the_js_radix_form() {
    let ms = 1_760_000_000_000_i64;
    let text = to_base36(ms);
    assert_eq!(i64::from_str_radix(&text, 36).ok(), Some(ms));
    assert_eq!(to_base36(0), "0");
    assert_eq!(to_base36(35), "z");
    assert_eq!(to_base36(36), "10");
}

fn sample() -> RecordingMeta {
    RecordingMeta {
        id: "2026-10-15/term-a-1".into(),
        terminal_id: "term-a".into(),
        project_id: None,
        project_name: "Billing".into(),
        agent: "codex".into(),
        title: "مرحبا".into(),
        cwd: "C:\\work\\billing".into(),
        started_at: 1_760_000_000_000,
        ended_at: Some(1_760_000_005_000),
        exit_code: Some(0),
        end_reason: Some("size-limit".into()),
        cols: 100,
        rows: 30,
    }
}

#[test]
fn sidecar_round_trips_through_json() {
    let meta = sample();
    let back = RecordingMeta::from_json(&meta.to_json(), &meta.id);
    assert_eq!(back.as_ref(), Some(&meta));
}

#[test]
fn sidecar_reads_null_and_unknown_values_the_way_electron_does() {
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

#[test]
fn sidecar_without_terminal_or_start_time_is_not_a_recording() {
    assert!(RecordingMeta::from_json(r#"{"startedAt":1}"#, "2026-10-15/a").is_none());
    assert!(RecordingMeta::from_json(r#"{"terminalId":"a"}"#, "2026-10-15/a").is_none());
    assert!(RecordingMeta::from_json("not json", "2026-10-15/a").is_none());
    assert!(RecordingMeta::from_json("[1,2]", "2026-10-15/a").is_none());
}
