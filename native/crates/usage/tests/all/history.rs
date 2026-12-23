use chrono::{Local, TimeZone};
use dawsha_usage::history::{
    record_readings, sanitize_history, serialize_history, StatusReading, UsageHistory,
    WindowReading,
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
