use chrono::{Local, TimeZone};
use dawsha_usage::history::{
    record_readings, sanitize_history, serialize_history, StatusReading, UsageHistory,
    WindowReading, MAX_COST_ENTRIES, MAX_LIMIT_READINGS,
};
use serde_json::json;

fn at(day: u32, hour: u32, minute: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 10, day, hour, minute, 0)
        .earliest()
        .unwrap()
        .timestamp_millis()
}

fn reading(received_at: i64, five: f64, cost: Option<f64>, session: &str) -> StatusReading {
    StatusReading {
        session_id: session.into(),
        cwd: Some("C:\\work\\acme-web".into()),
        cost_usd: cost,
        received_at,
        windows: vec![WindowReading {
            key: "five_hour".into(),
            percent: five,
            resets_at: None,
        }],
    }
}

#[test]
fn records_a_cost_per_session_and_a_limit_reading_only_when_something_changed_or_time_passed() {
    let first = record_readings(
        &UsageHistory::default(),
        &[reading(at(8, 9, 0), 20.0, Some(1.25), "s1")],
    )
    .unwrap();
    assert_eq!(first.limits.len(), 1);
    assert_eq!(first.costs["s1"].usd, 1.25);
    assert!(record_readings(&first, &[reading(at(8, 9, 5), 20.0, Some(1.25), "s1")]).is_none());
    let moved = record_readings(&first, &[reading(at(8, 9, 6), 21.0, Some(1.5), "s1")]).unwrap();
    assert_eq!(moved.limits.len(), 2);
    assert_eq!(moved.costs["s1"].usd, 1.5);
    let aged = record_readings(&moved, &[reading(at(8, 9, 30), 21.0, Some(1.5), "s1")]).unwrap();
    assert_eq!(aged.limits.len(), 3);
}

#[test]
fn ignores_older_readings_and_sessions_without_a_cost() {
    let history = record_readings(
        &UsageHistory::default(),
        &[reading(at(8, 9, 0), 20.0, None, "s1")],
    )
    .unwrap();
    assert!(history.costs.is_empty());
    assert!(record_readings(&history, &[reading(at(8, 8, 0), 99.0, None, "s1")]).is_none());
}

#[test]
fn keeps_only_the_newest_readings_and_costs() {
    let many: Vec<StatusReading> = (0..MAX_LIMIT_READINGS + 5)
        .map(|i| {
            reading(
                1_000_000 + i as i64 * 20 * 60_000,
                (i % 100) as f64,
                None,
                &format!("s{i}"),
            )
        })
        .collect();
    let kept = record_readings(&UsageHistory::default(), &many).unwrap();
    assert_eq!(kept.limits.len(), MAX_LIMIT_READINGS);
    let costs: Vec<StatusReading> = (0..MAX_COST_ENTRIES + 5)
        .map(|i| {
            reading(
                1_000_000 + i as i64,
                10.0,
                Some(i as f64 + 1.0),
                &format!("c{i}"),
            )
        })
        .collect();
    let costed = record_readings(&UsageHistory::default(), &costs).unwrap();
    assert_eq!(costed.costs.len(), MAX_COST_ENTRIES);
    assert!(!costed.costs.contains_key("c0"));
    assert!(costed
        .costs
        .contains_key(&format!("c{}", MAX_COST_ENTRIES + 4)));
}

#[test]
fn round_trips_through_the_file_format_and_drops_malformed_entries() {
    let history = record_readings(
        &UsageHistory::default(),
        &[reading(at(8, 9, 0), 20.0, Some(1.25), "s1")],
    )
    .unwrap();
    let text = serialize_history(&history).to_string();
    let back = sanitize_history(&serde_json::from_str(&text).unwrap());
    assert_eq!(back, history);
    let dirty = sanitize_history(&json!({
        "limits": [{ "at": 1, "w": { "five_hour": 250, "bad": "x" } }, { "at": "x", "w": {} }, "junk", { "at": 2, "w": {} }],
        "costs": { "a": { "at": 1, "usd": -3 }, "b": { "at": 2, "usd": 4, "cwd": 7 }, "c": "junk" }
    }));
    assert_eq!(dirty.limits.len(), 1);
    assert_eq!(dirty.limits[0].windows["five_hour"], 100.0);
    assert_eq!(dirty.costs.len(), 1);
    assert_eq!(dirty.costs["b"].usd, 4.0);
    assert_eq!(dirty.costs["b"].cwd, None);
    assert_eq!(sanitize_history(&json!("nope")), UsageHistory::default());
}

#[test]
fn keeps_reset_times_with_their_windows_and_writes_version_one() {
    let mut status = reading(5000, 62.0, None, "s");
    status.windows = vec![
        WindowReading {
            key: "seven_day".into(),
            percent: 18.0,
            resets_at: Some(9_000_000),
        },
        WindowReading {
            key: "five_hour".into(),
            percent: 62.0,
            resets_at: Some(8_000_000),
        },
    ];
    let history = record_readings(&UsageHistory::default(), &[status]).unwrap();
    let stored = serialize_history(&history);
    assert_eq!(stored["v"], 1);
    assert_eq!(stored["limits"][0]["r"]["five_hour"], 8_000_000);
    let loaded = sanitize_history(&stored);
    assert_eq!(
        loaded.limits[0].resets.as_ref().unwrap()["seven_day"],
        9_000_000
    );
}
