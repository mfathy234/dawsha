use dawsha_accounts::LimitWindow;
use dawsha_agents::codex_limits::{parse_codex_limits, read_codex_limits};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const ID: &str = "019b2c4e-7f1a-7c33-9a1e-0123456789ab";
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
    let dir = std::env::temp_dir().join(format!(
        "dawsha-codex-limits-{name}-{}",
        crate::support::unique()
    ));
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
