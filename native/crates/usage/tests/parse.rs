use chrono::{Local, TimeZone, Utc};
use dawsha_usage::agent::{project_key_for, Agent, Project};
use dawsha_usage::parse::{parse_usage_text, UsageParser};
use dawsha_usage::time::{hour_key, parse_time, to_millis};
use serde_json::{json, Value};

fn at(day: u32, hour: u32, minute: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 10, day, hour, minute, 0)
        .earliest()
        .unwrap()
        .timestamp_millis()
}

fn iso(day: u32, hour: u32, minute: u32) -> String {
    Local
        .with_ymd_and_hms(2026, 10, day, hour, minute, 0)
        .unwrap()
        .to_rfc3339()
}

fn lines(records: &[Value]) -> String {
    records
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

fn claude_line(id: &str, when: &str, usage: Value) -> Value {
    json!({
        "type": "assistant",
        "timestamp": when,
        "cwd": "C:\\work\\acme-web",
        "sessionId": "sess-1",
        "message": { "id": id, "role": "assistant", "content": [], "usage": usage }
    })
}

#[test]
fn claude_counts_input_output_and_cache_writes_as_tokens_and_reads_apart() {
    let usage = json!({ "input_tokens": 10, "output_tokens": 200, "cache_creation_input_tokens": 1000, "cache_read_input_tokens": 5000 });
    let text = lines(&[
        claude_line("m1", &iso(8, 9, 5), usage),
        claude_line(
            "m2",
            &iso(8, 9, 40),
            json!({ "input_tokens": 5, "output_tokens": 5 }),
        ),
        claude_line(
            "m3",
            &iso(8, 14, 0),
            json!({ "input_tokens": 1, "output_tokens": 2 }),
        ),
    ]);
    let file = parse_usage_text(Agent::Claude, &text);
    assert_eq!(file.agent, Agent::Claude);
    assert_eq!(file.session_id.as_deref(), Some("sess-1"));
    assert_eq!(file.cwd.as_deref(), Some("C:\\work\\acme-web"));
    let nine = file.hours.get(&hour_key(at(8, 9, 0))).unwrap();
    assert_eq!((nine.tokens, nine.cache_read), (1220.0, 5000.0));
    let two = file.hours.get(&hour_key(at(8, 14, 0))).unwrap();
    assert_eq!((two.tokens, two.cache_read), (3.0, 0.0));
}

#[test]
fn claude_counts_a_streamed_message_once_with_its_largest_figures() {
    let text = lines(&[
        claude_line(
            "m1",
            &iso(8, 9, 0),
            json!({ "input_tokens": 10, "output_tokens": 1 }),
        ),
        claude_line(
            "m1",
            &iso(8, 9, 1),
            json!({ "input_tokens": 10, "output_tokens": 150 }),
        ),
        claude_line(
            "m1",
            &iso(8, 9, 2),
            json!({ "input_tokens": 10, "output_tokens": 150 }),
        ),
    ]);
    let file = parse_usage_text(Agent::Claude, &text);
    assert_eq!(
        file.hours.get(&hour_key(at(8, 9, 0))).unwrap().tokens,
        160.0
    );
}

#[test]
fn claude_skips_other_records_untimed_lines_broken_lines_and_blank_lines() {
    let text = [
        json!({ "type": "user", "message": { "content": "hi", "usage": { "input_tokens": 99 } } })
            .to_string(),
        claude_line("m1", "not a time", json!({ "input_tokens": 3 })).to_string(),
        "{\"type\":\"assistant\",\"message\":{\"usage\":".to_string(),
        String::new(),
        json!({ "type": "assistant", "timestamp": iso(8, 9, 0), "message": { "id": "x" } })
            .to_string(),
    ]
    .join("\n");
    assert!(parse_usage_text(Agent::Claude, &text).hours.is_empty());
}

#[test]
fn negative_and_missing_numbers_count_as_zero() {
    let mut parser = UsageParser::for_agent(Agent::Claude);
    parser.push(
        &claude_line(
            "m1",
            &iso(8, 9, 0),
            json!({ "input_tokens": -5, "output_tokens": 7 }),
        )
        .to_string(),
    );
    let file = parser.finish();
    assert_eq!(file.hours.get(&hour_key(at(8, 9, 0))).unwrap().tokens, 7.0);
}

#[test]
fn claude_reads_crlf_line_ends_through_the_trailing_return() {
    let line = format!(
        "{}\r",
        claude_line(
            "m1",
            &iso(8, 9, 0),
            json!({ "input_tokens": 4, "output_tokens": 6 })
        )
    );
    let mut parser = UsageParser::for_agent(Agent::Claude);
    parser.push(&line);
    assert_eq!(
        parser
            .finish()
            .hours
            .get(&hour_key(at(8, 9, 0)))
            .unwrap()
            .tokens,
        10.0
    );
}

fn codex_meta(id: &str, cwd: &str) -> Value {
    json!({ "type": "session_meta", "timestamp": iso(8, 9, 0), "payload": { "id": id, "cwd": cwd } })
}

fn codex_count(when: &str, input: f64, cached: f64, output: f64) -> Value {
    json!({
        "type": "event_msg",
        "timestamp": when,
        "payload": { "type": "token_count", "info": { "total_token_usage": { "input_tokens": input, "cached_input_tokens": cached, "output_tokens": output } } }
    })
}

#[test]
fn codex_turns_running_totals_into_hourly_amounts() {
    let text = lines(&[
        codex_meta("rollout-1", "C:\\work\\billing-api"),
        codex_count(&iso(8, 9, 10), 1000.0, 200.0, 100.0),
        codex_count(&iso(8, 9, 50), 3000.0, 1200.0, 400.0),
        codex_count(&iso(8, 16, 0), 4000.0, 1500.0, 450.0),
    ]);
    let file = parse_usage_text(Agent::Codex, &text);
    assert_eq!(file.session_id.as_deref(), Some("rollout-1"));
    assert_eq!(file.cwd.as_deref(), Some("C:\\work\\billing-api"));
    let nine = file.hours.get(&hour_key(at(8, 9, 0))).unwrap();
    assert_eq!((nine.tokens, nine.cache_read), (2200.0, 1200.0));
    let four = file.hours.get(&hour_key(at(8, 16, 0))).unwrap();
    assert_eq!((four.tokens, four.cache_read), (750.0, 300.0));
}

#[test]
fn codex_starts_again_from_zero_when_totals_drop_and_ignores_readings_without_usage() {
    let text = lines(&[
        codex_count(&iso(8, 9, 0), 1000.0, 0.0, 100.0),
        json!({ "type": "event_msg", "timestamp": iso(8, 10, 0), "payload": { "type": "token_count", "info": null } }),
        codex_count(&iso(8, 11, 0), 200.0, 0.0, 50.0),
    ]);
    let file = parse_usage_text(Agent::Codex, &text);
    assert_eq!(
        file.hours.get(&hour_key(at(8, 9, 0))).unwrap().tokens,
        1100.0
    );
    assert!(!file.hours.contains_key(&hour_key(at(8, 10, 0))));
    assert_eq!(
        file.hours.get(&hour_key(at(8, 11, 0))).unwrap().tokens,
        250.0
    );
}

#[test]
fn codex_ignores_unrelated_events() {
    let text = json!({ "type": "event_msg", "timestamp": iso(8, 9, 0), "payload": { "type": "user_message" } }).to_string();
    assert!(parse_usage_text(Agent::Codex, &text).hours.is_empty());
}

#[test]
fn antigravity_reads_planner_steps_with_their_cache_reads() {
    let text = lines(&[
        json!({ "type": "USER_INPUT", "created_at": iso(8, 9, 0), "content": "hi" }),
        json!({ "type": "PLANNER_RESPONSE", "created_at": iso(8, 9, 0), "input_tokens": 700, "cache_read_tokens": 200, "output_tokens": 50 }),
        json!({ "type": "PLANNER_RESPONSE", "created_at": "bad time", "input_tokens": 1 }),
    ]);
    let file = parse_usage_text(Agent::Agy, &text);
    assert_eq!(file.agent, Agent::Agy);
    assert_eq!(file.session_id, None);
    let hour = file.hours.get(&hour_key(at(8, 9, 0))).unwrap();
    assert_eq!((hour.tokens, hour.cache_read), (750.0, 200.0));
}

#[test]
fn project_folders_match_the_deepest_containing_folder() {
    let projects = vec![
        Project {
            id: "acme".into(),
            name: "acme-web".into(),
            folder: "C:\\work\\acme-web".into(),
        },
        Project {
            id: "acme-docs".into(),
            name: "docs".into(),
            folder: "C:\\work\\acme-web\\docs".into(),
        },
        Project {
            id: "arabic".into(),
            name: "مشروع".into(),
            folder: "C:\\work\\مشروع".into(),
        },
    ];
    assert_eq!(
        project_key_for(Some("c:/work/ACME-web/"), &projects).as_deref(),
        Some("acme")
    );
    assert_eq!(
        project_key_for(Some("C:\\work\\acme-web\\docs\\guide"), &projects).as_deref(),
        Some("acme-docs")
    );
    assert_eq!(
        project_key_for(Some("C:\\work\\acme-web-compare-x7k2p9-a"), &projects),
        None
    );
    assert_eq!(project_key_for(Some("D:\\elsewhere"), &projects), None);
    assert_eq!(project_key_for(None, &projects), None);
    assert_eq!(
        project_key_for(Some("C:\\work\\مشروع\\src"), &projects).as_deref(),
        Some("arabic")
    );
}

#[test]
fn times_accept_seconds_milliseconds_and_iso_text() {
    assert_eq!(
        parse_time(Some(&json!(1_700_000_000))),
        Some(1_700_000_000_000)
    );
    assert_eq!(
        parse_time(Some(&json!(1_700_000_000_500i64))),
        Some(1_700_000_000_500)
    );
    let utc = Utc
        .with_ymd_and_hms(2026, 10, 8, 9, 5, 0)
        .unwrap()
        .timestamp_millis();
    assert_eq!(parse_time(Some(&json!("2026-10-08T09:05:00Z"))), Some(utc));
    assert_eq!(parse_time(Some(&json!("nope"))), None);
    assert_eq!(parse_time(Some(&json!(true))), None);
    assert_eq!(parse_time(None), None);
    assert_eq!(to_millis(f64::NAN), None);
}
