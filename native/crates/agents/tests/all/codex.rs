use dawsha_agents::codex::{parse_meta, rollout_id, RolloutMeta};

const ID: &str = "019b2c4e-7f1a-7c33-9a1e-0123456789ab";

#[test]
fn rollout_names_give_their_session_id() {
    assert_eq!(
        rollout_id(&format!("rollout-2026-12-01T10-00-00-{ID}.jsonl")).as_deref(),
        Some(ID)
    );
    assert_eq!(
        rollout_id(&format!("rollout-{ID}.jsonl")),
        None,
        "needs a dash before the id"
    );
    assert_eq!(
        rollout_id(&format!("rollout-2026-12-01T10-00-00-{ID}.json")),
        None
    );
    assert_eq!(rollout_id(&format!("session-2026-{ID}.jsonl")), None);
    assert_eq!(
        rollout_id("rollout-2026-12-01T10-00-00-019b2c4e-7f1a-7c33-9a1e-0123456789zz.jsonl"),
        None
    );
    assert_eq!(rollout_id("rollout-.jsonl"), None);
}

fn meta(payload: serde_json::Value) -> String {
    serde_json::json!({"type": "session_meta", "payload": payload}).to_string()
}

#[test]
fn session_meta_is_read() {
    let line = meta(
        serde_json::json!({"id": ID, "cwd": "C:\\Work", "timestamp": "2026-12-01T10:00:00Z", "originator": "codex_cli_rs", "source": "cli"}),
    );
    assert_eq!(
        parse_meta(&line),
        Some(RolloutMeta {
            session_id: ID.into(),
            cwd: "C:\\Work".into(),
            headless: false,
            subagent: false,
            forked_from_id: None
        })
    );
}

#[test]
fn session_meta_reads_the_parent_of_a_fork() {
    let line = meta(serde_json::json!({
        "id": ID,
        "cwd": "C:\\Work",
        "timestamp": "2026-12-01T10:00:00Z",
        "forked_from_id": "source-id"
    }));
    assert_eq!(
        parse_meta(&line).expect("meta").forked_from_id.as_deref(),
        Some("source-id")
    );
}

#[test]
fn headless_and_subagent_sessions_are_marked() {
    let exec = meta(
        serde_json::json!({"id": ID, "cwd": "C:\\W", "timestamp": "t", "originator": "codex_exec"}),
    );
    assert!(parse_meta(&exec).expect("meta").headless);
    let child = meta(
        serde_json::json!({"id": ID, "cwd": "C:\\W", "timestamp": "t", "source": {"subagent": {"parent": "x"}}}),
    );
    let child = parse_meta(&child).expect("meta");
    assert!(child.headless && child.subagent);
    let thread = meta(
        serde_json::json!({"id": ID, "cwd": "C:\\W", "timestamp": "t", "thread_source": "subagent"}),
    );
    assert!(parse_meta(&thread).expect("meta").subagent);
}
