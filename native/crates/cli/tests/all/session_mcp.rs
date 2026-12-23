//! The plan and checks tools reach the window only with validated words.

use dawsha_cli::session_mcp::request_args;
use serde_json::json;

#[test]
fn only_validated_words_reach_the_window() {
    let set = request_args(
        "plan_set",
        &json!({ "steps": [{ "text": " Read it " }, { "text": "Fix it", "status": "in_progress" }] }),
    )
    .expect("a plan");
    assert_eq!(set[..2], ["plan", "set"]);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&set[2]).expect("json"),
        json!([{ "text": "Read it", "status": "pending" }, { "text": "Fix it", "status": "in_progress" }])
    );
    for (name, input) in [
        ("plan_set", json!({ "steps": [] })),
        ("plan_set", json!({ "steps": [{ "text": "a\u{1b}[2J" }] })),
        ("plan_step", json!({ "step": 0, "status": "completed" })),
        ("plan_step", json!({ "step": 1, "status": "gone" })),
        ("todos_add", json!({ "text": "a", "project": "other" })),
        ("checks_run", json!({ "command": "del" })),
        ("checks_delete", json!({})),
    ] {
        assert!(request_args(name, &input).is_err(), "{name} {input}");
    }
}
