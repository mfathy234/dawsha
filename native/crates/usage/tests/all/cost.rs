use dawsha_usage::agent::{Agent, Project};
use dawsha_usage::charge::count_once;
use dawsha_usage::ledger::{releases, sessions, Tag};
use dawsha_usage::parse::{parse_usage_text, UsageFile};
use dawsha_usage::price::{price, Tier, Tokens};
use serde_json::{json, Value};

fn claude(id: &str, at: i64, model: &str, output: u64) -> Value {
    json!({ "type": "assistant", "timestamp": at, "cwd": "C:/work/web-app", "sessionId": "s1", "message": {
        "id": id, "model": model, "usage": { "input_tokens": 0, "output_tokens": output } } })
}

fn file(lines: &[Value], helper: bool) -> UsageFile {
    let text: Vec<String> = lines.iter().map(Value::to_string).collect();
    let mut file = parse_usage_text(Agent::Claude, &text.join("\n"));
    file.helper = helper;
    file
}

fn web() -> Vec<Project> {
    vec![Project {
        id: "web".into(),
        name: "web-app".into(),
        folder: "C:/work/web-app".into(),
    }]
}

#[test]
fn a_price_is_given_only_for_an_exact_model_and_the_way_it_was_asked() {
    let tokens = Tokens {
        input: 1e6,
        output: 1e6,
        cache_read: 1e6,
        write_short: 1e6,
        write_long: 1e6,
    };
    let of = |model: &str, tier: Tier| price(model, tier, &tokens, 0.0);
    let plain = Tier::default();
    assert_eq!(of("claude-haiku-4-5-20251001", plain), Some(9.35));
    assert_eq!(of("claude-haiku-4-5-mini", plain), None);
    assert_eq!(of("claude-opus", plain), None);
    assert_eq!(of("codex-auto-review", plain), None);
    let long = Tier {
        long: true,
        ..plain
    };
    let small = of("claude-haiku-5-5", plain).unwrap();
    assert!((of("claude-haiku-5-5", long).unwrap() - small * 5.0).abs() < 1e-9);
    let fast = Tier {
        fast: true,
        ..plain
    };
    assert_eq!(of("claude-sonnet-5-6", fast), None);
}

#[test]
fn a_message_in_a_session_and_its_helper_is_counted_once() {
    let first = claude("m1", 1_000, "claude-sonnet-5-6", 1_000_000);
    let own = claude("m2", 2_000, "claude-haiku-5-5", 1_000_000);
    let mut files = vec![
        file(&[first.clone(), own], true),
        file(&[first.clone(), first], false),
    ];
    count_once(&mut files);
    let found = sessions(&files, &web(), 0, i64::MAX);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].helpers, 1);
    assert_eq!(found[0].total.cost(), Some(10.5));
    assert_eq!(found[0].parts[0].amount.cost(), Some(10.0));
    assert_eq!(found[0].parts[1].label, "Haiku helper");
}

#[test]
fn codex_counts_the_growth_of_its_totals_and_not_what_a_fork_inherited() {
    let reading = |input: u64, cached: u64, output: u64, last: u64| {
        json!({ "type": "event_msg", "timestamp": 1_000, "payload": { "type": "token_count", "info": {
            "total_token_usage": { "input_tokens": input, "cached_input_tokens": cached, "output_tokens": output },
            "last_token_usage": { "input_tokens": last, "cached_input_tokens": 0, "output_tokens": output } } } })
    };
    let lines = [
        json!({ "type": "session_meta", "payload": { "id": "child", "session_id": "root", "thread_source": "subagent" } }),
        json!({ "type": "turn_context", "payload": { "model": "gpt-6-luna" } }),
        reading(1_000_500, 0, 0, 500),
        reading(1_001_000, 400, 0, 500),
    ];
    let text: Vec<String> = lines.iter().map(Value::to_string).collect();
    let file = parse_usage_text(Agent::Codex, &text.join("\n"));
    assert_eq!(file.session_id.as_deref(), Some("root"));
    let mut sum = Tokens::default();
    file.charges.iter().for_each(|c| sum.add(&c.tokens));
    assert_eq!((sum.input, sum.cache_read), (600.0, 400.0));
}

#[test]
fn a_release_holds_what_was_used_after_the_tag_before_it() {
    let tag = |name: &str, at| Tag {
        name: name.into(),
        at,
        words: String::new(),
    };
    let lines = [
        claude("a", 1_000_000_000_500, "claude-sonnet-5-6", 100_000),
        claude("b", 1_000_000_001_500, "claude-sonnet-5-6", 200_000),
        claude("c", 1_000_000_002_500, "claude-sonnet-5-6", 300_000),
    ];
    let tags = [
        tag("1.1.0", 1_000_000_002_000),
        tag("1.0.0", 1_000_000_001_000),
    ];
    let rows = releases(&[file(&lines, false)], &web(), "web", &tags, "", 4);
    let got: Vec<_> = rows
        .iter()
        .map(|r| (r.name.as_str(), r.total.usd))
        .collect();
    assert_eq!(got, [("Next", 3.0), ("1.1.0", 2.0), ("1.0.0", 1.0)]);
}
