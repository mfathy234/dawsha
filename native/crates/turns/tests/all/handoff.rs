use dawsha_agents::scan::Agent;
use dawsha_turns::handoff::*;
use serde_json::json;

const ESC: char = '\u{1b}';
const BEL: char = '\u{7}';

fn input() -> HandoffInput {
    HandoffInput {
        from: Agent::Claude,
        project_name: "acme-web".to_string(),
        title: Some("Fix flaky login test".to_string()),
        files: vec![
            "tests/login.spec.ts".into(),
            "src/auth/redirect.ts".into(),
            "playwright.config.ts".into(),
        ],
        plan: Some(HandoffPlan {
            title: Some("Stabilise login".into()),
            done: 4,
            total: 6,
        }),
        check: Some(HandoffCheck {
            kind: CheckKind::Test,
            ok: false,
            summary: Some("41 passed 1 failed".into()),
        }),
        output: "Running login spec\ntimeout waiting for #dashboard\n".to_string(),
    }
}

#[test]
fn strip_ansi_removes_colours_cursor_moves_titles_and_stray_control_characters() {
    let raw = format!("{ESC}[1m{ESC}[31mFAIL{ESC}[0m login{ESC}[2K{ESC}[1G {ESC}]0;window title{BEL}done{ESC}(B\u{8}\r\n");
    assert_eq!(strip_ansi(&raw), "FAIL login done\n");
    assert_eq!(strip_ansi("a\tb\nc"), "a\tb\nc");
    assert_eq!(
        strip_ansi("مرحبا\u{1b}[32m بالعالم\u{1b}[0m"),
        "مرحبا بالعالم"
    );
}

#[test]
fn build_handoff_writes_goal_files_progress_last_error_and_recent_output() {
    let text = build_handoff(&input());
    assert!(text.starts_with("Continue this task. Handoff from Claude Code in acme-web."));
    assert!(text.contains("Goal: Fix flaky login test"));
    assert!(text.contains(
        "Files touched (3):\n- tests/login.spec.ts\n- src/auth/redirect.ts\n- playwright.config.ts"
    ));
    assert!(text.contains("What's done: 4 of 6 plan steps done (Stabilise login). Last test: failed, 41 passed 1 failed."));
    assert!(text.contains("What's left: 2 plan steps."));
    assert!(text.contains("Last error: test failed: 41 passed 1 failed"));
    assert!(text.contains("Recent terminal output (last 40 lines at most):\nRunning login spec\ntimeout waiting for #dashboard"));
}

#[test]
fn build_handoff_stays_under_the_size_limit_by_cutting_the_oldest_output_first() {
    let output: String = (0..200)
        .map(|i| format!("output line number {i} {}", "x".repeat(150)))
        .collect::<Vec<_>>()
        .join("\n");
    let text = build_handoff(&HandoffInput { output, ..input() });
    assert!(text.chars().count() <= HANDOFF_TOTAL_MAX);
    assert!(text.contains("output line number 199"));
    assert!(!text.contains("output line number 100 "));
}

#[test]
fn a_transcript_request_accepts_only_a_project_a_known_agent_and_a_plain_session_id() {
    let good = parse_handoff_request(
        &json!({ "projectId": "smoke", "agent": "codex", "sessionId": "019aaaaa-0000-7000-8000-0000000000aa" }),
    );
    let good = good.expect("valid request");
    assert_eq!(good.agent, Agent::Codex);
    assert_eq!(good.session_id, "019aaaaa-0000-7000-8000-0000000000aa");
    assert_eq!(good.cut, None);
    let bad = [
        json!(null),
        json!("x"),
        json!({ "projectId": "smoke", "agent": "shell", "sessionId": "abc" }),
        json!({ "projectId": "smoke", "agent": "claude", "sessionId": "../../etc/passwd" }),
        json!({ "projectId": "smoke", "agent": "claude", "sessionId": "a b" }),
        json!({ "projectId": "", "agent": "claude", "sessionId": "abc" }),
        json!({ "projectId": "smoke", "agent": "claude", "sessionId": "a".repeat(200) }),
        json!({ "projectId": "smoke", "agent": "claude", "sessionId": 5 }),
    ];
    for value in bad {
        assert!(
            parse_handoff_request(&value).is_none(),
            "{value} should be refused"
        );
    }
}

#[test]
fn handoff_files_are_named_project_agent_date_time_with_safe_names() {
    let when = StampParts {
        year: 2026,
        month: 10,
        day: 20,
        hour: 9,
        minute: 5,
        second: 7,
    };
    assert_eq!(
        handoff_file_name("billing-api", Agent::Claude, when),
        "billing-api-claude-20261020-090507.md"
    );
    assert_eq!(
        handoff_file_name(r"..\My: Project/x", Agent::Codex, when),
        "My-Project-x-codex-20261020-090507.md"
    );
    assert_eq!(
        handoff_file_name("***", Agent::Codex, when),
        "project-codex-20261020-090507.md"
    );
    assert_eq!(
        handoff_file_name("مشروع", Agent::Agy, when),
        "project-agy-20261020-090507.md"
    );
    let long = "a".repeat(60);
    assert_eq!(
        handoff_file_name(&long, Agent::Claude, when).len(),
        40 + "-claude-20261020-090507.md".len()
    );
}

#[test]
fn stale_handoffs_keep_the_newest_fifty_and_only_name_markdown_files() {
    let mut files: Vec<(String, f64)> = (0..53).map(|i| (format!("f{i}.md"), i as f64)).collect();
    files.push(("notes.txt".to_string(), 0.0));
    let mut stale = stale_handoffs(&files, HANDOFF_KEEP_FILES);
    stale.sort();
    assert_eq!(HANDOFF_KEEP_FILES, 50);
    assert_eq!(stale, vec!["f0.md", "f1.md", "f2.md"]);
    assert!(stale_handoffs(&files[..10], HANDOFF_KEEP_FILES).is_empty());
}
