use chrono::{Local, TimeZone};
use dawsha_usage::agent::Agent;
use dawsha_usage::parse::parse_usage_text;
use dawsha_usage::time::hour_key;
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
