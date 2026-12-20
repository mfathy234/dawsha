use dawsha_accounts::{LimitEntry, LimitWindow};
use dawsha_agents::codex_limits::{parse_codex_limits, read_codex_limits};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const ID: &str = "019b2c4e-7f1a-7c33-9a1e-0123456789ab";
const STAMP_MS: i64 = 1_793_268_000_000;

fn line(rate_limits: serde_json::Value, timestamp: &str) -> String {
    serde_json::json!({
        "timestamp": timestamp,
        "type": "event_msg",
        "payload": {"type": "token_count", "info": null, "rate_limits": rate_limits}
    })
    .to_string()
}

fn full() -> serde_json::Value {
    serde_json::json!({
        "primary": {"used_percent": 99, "window_minutes": 300, "resets_at": 1793273411},
        "secondary": {"used_percent": 15, "window_minutes": 10080, "resets_at": 1793860211},
        "plan_type": "plus"
    })
}

fn window(key: &str, label: &str, percent: f64, resets_at: Option<i64>) -> LimitWindow {
    LimitWindow {
        key: key.into(),
        label: label.into(),
        percent,
        resets_at,
    }
}

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dawsha-codex-limits-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn write_rollout(home: &Path, name: &str, text: &str, age_secs: u64) -> PathBuf {
    let path = home.join("sessions").join("2026").join("12").join(name);
    fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    fs::write(&path, text).expect("write");
    let file = fs::File::options().write(true).open(&path).expect("open");
    file.set_modified(SystemTime::now() - Duration::from_secs(age_secs))
        .expect("set time");
    path
}

#[test]
fn reads_both_windows_and_the_timestamp() {
    let reading = parse_codex_limits(&line(full(), "2026-10-29T10:00:00.000Z")).expect("reading");
    assert_eq!(reading.at, Some(STAMP_MS));
    assert_eq!(
        reading.windows,
        vec![
            window("five_hour", "5h", 99.0, Some(1_793_273_411_000)),
            window("seven_day", "week", 15.0, Some(1_793_860_211_000)),
        ]
    );
}

#[test]
fn skips_newer_lines_whose_windows_are_both_null() {
    let text = [
        line(full(), "2026-10-29T10:00:00.000Z"),
        line(
            serde_json::json!({"primary": null, "secondary": null}),
            "2026-10-29T11:00:00.000Z",
        ),
    ]
    .join("\n");
    let reading = parse_codex_limits(&text).expect("reading");
    assert_eq!(reading.windows.len(), 2);
    assert_eq!(reading.at, Some(STAMP_MS));
}

#[test]
fn takes_one_window_when_the_other_is_null() {
    let limits = serde_json::json!({"primary": full()["primary"].clone(), "secondary": null});
    let reading = parse_codex_limits(&line(limits, "2026-10-29T10:00:00.000Z")).expect("reading");
    let keys: Vec<&str> = reading.windows.iter().map(|w| w.key.as_str()).collect();
    assert_eq!(keys, ["five_hour"]);
}

#[test]
fn names_other_window_lengths_from_their_minutes() {
    let limits = serde_json::json!({
        "primary": {"used_percent": 5, "window_minutes": 1440, "resets_at": 1},
        "secondary": {"used_percent": 6, "window_minutes": 90}
    });
    let reading = parse_codex_limits(&line(limits, "2026-10-29T10:00:00.000Z")).expect("reading");
    assert_eq!(
        reading.windows[0],
        window("window_1440m", "1d", 5.0, Some(1000))
    );
    assert_eq!(reading.windows[1], window("window_90m", "90m", 6.0, None));
}

#[test]
fn a_window_without_a_length_is_named_by_its_slot() {
    let limits = serde_json::json!({"primary": {"used_percent": 1}, "secondary": null});
    let reading = parse_codex_limits(&line(limits, "2026-10-29T10:00:00.000Z")).expect("reading");
    assert_eq!(reading.windows, vec![window("primary", "limit", 1.0, None)]);
}

#[test]
fn clamps_percentages_into_range() {
    let limits = serde_json::json!({"primary": {"used_percent": 140, "window_minutes": 300}});
    let reading = parse_codex_limits(&line(limits, "2026-10-29T10:00:00.000Z")).expect("reading");
    assert_eq!(reading.windows[0].percent, 100.0);
}

#[test]
fn survives_missing_fields_garbage_and_a_cut_first_line() {
    assert_eq!(parse_codex_limits(""), None);
    assert_eq!(parse_codex_limits("not json rate_limits"), None);
    assert_eq!(
        parse_codex_limits(&line(
            serde_json::json!({"primary": {"window_minutes": 300}}),
            "2026-10-29T10:00:00.000Z"
        )),
        None
    );
    assert_eq!(
        parse_codex_limits(&line(
            serde_json::json!({"primary": {"used_percent": "x"}}),
            "2026-10-29T10:00:00.000Z"
        )),
        None
    );
    let no_stamp = serde_json::json!({
        "type": "event_msg",
        "payload": {"type": "token_count", "rate_limits": {"primary": {"used_percent": 1}}}
    })
    .to_string();
    let reading = parse_codex_limits(&format!("{{\"cut\":\n{no_stamp}")).expect("reading");
    assert_eq!(reading.at, None);
    assert_eq!(reading.windows, vec![window("primary", "limit", 1.0, None)]);
}

#[test]
fn ignores_other_event_types() {
    let other = serde_json::json!({
        "type": "event_msg",
        "payload": {"type": "agent_message", "rate_limits": full()}
    })
    .to_string();
    assert_eq!(parse_codex_limits(&other), None);
}

#[test]
fn reads_the_newest_rollout_under_the_home_folder() {
    let home = temp("newest");
    let older = line(full(), "2026-10-29T10:00:00.000Z");
    let newer_limits =
        serde_json::json!({"primary": {"used_percent": 42, "window_minutes": 300, "resets_at": 1}});
    let newer = line(newer_limits, "2026-10-29T12:00:00.000Z");
    write_rollout(
        &home,
        &format!("rollout-2026-10-29T10-00-00-{ID}.jsonl"),
        &older,
        600,
    );
    write_rollout(
        &home,
        "rollout-2026-10-29T12-00-00-019b2c4e-7f1a-7c33-9a1e-0123456789ac.jsonl",
        &newer,
        60,
    );
    let entry = read_codex_limits(&home).expect("entry");
    assert_eq!(
        entry.windows,
        vec![window("five_hour", "5h", 42.0, Some(1000))]
    );
    assert_eq!(entry.at, 1_793_268_000_000 + 2 * 3_600_000);
}

#[test]
fn falls_back_to_the_file_time_when_the_line_has_no_timestamp() {
    let home = temp("file-time");
    let text = serde_json::json!({
        "type": "event_msg",
        "payload": {"type": "token_count", "rate_limits": full()}
    })
    .to_string();
    write_rollout(
        &home,
        &format!("rollout-2026-10-29T10-00-00-{ID}.jsonl"),
        &text,
        120,
    );
    let entry: LimitEntry = read_codex_limits(&home).expect("entry");
    assert!(entry.at > 0);
    assert_eq!(entry.windows.len(), 2);
}

#[test]
fn gives_nothing_without_sessions_or_limit_lines() {
    let missing = temp("missing");
    assert_eq!(read_codex_limits(&missing), None);
    let empty = temp("no-limits");
    write_rollout(
        &empty,
        &format!("rollout-2026-10-29T10-00-00-{ID}.jsonl"),
        "{\"type\":\"session_meta\"}",
        10,
    );
    assert_eq!(read_codex_limits(&empty), None);
    write_rollout(
        &empty,
        "session-notes.jsonl",
        &line(full(), "2026-10-29T10:00:00.000Z"),
        10,
    );
    assert_eq!(read_codex_limits(&empty), None);
}
