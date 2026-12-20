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
fn tail_lines_keeps_the_last_lines_trims_blank_edges_and_shortens_long_lines() {
    let mut output = String::from("\n\n");
    output.push_str(
        &(1..=60)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    output.push_str("\n\n\n");
    let lines = tail_lines(&output, 40);
    assert_eq!(lines.len(), 40);
    assert_eq!(lines[0], "line 21");
    assert_eq!(lines[39], "line 60");
    let long = format!("{}\n", "x".repeat(300));
    assert_eq!(tail_lines(&long, 40)[0].chars().count(), 200);
    assert!(tail_lines("  \n\n", 40).is_empty());
    assert!(tail_lines("", 40).is_empty());
}

#[test]
fn last_error_line_finds_the_last_failure_and_ignores_clean_results() {
    let lines: Vec<String> = [
        "Error: boom",
        "ok",
        "TimeoutError: waiting for #dashboard",
        "done",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(
        last_error_line(&lines).as_deref(),
        Some("TimeoutError: waiting for #dashboard")
    );
    let clean: Vec<String> = ["Build succeeded with 0 errors", "tests: 0 failed"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(last_error_line(&clean), None);
    assert_eq!(last_error_line(&["all fine".to_string()]), None);
    assert_eq!(last_error_line(&[]), None);
}

#[test]
fn parse_numstat_lists_changed_paths_once_including_binary_and_renamed() {
    let text = [
        "3\t1\tsrc/auth/redirect.ts",
        "-\t-\tdocs/logo.png",
        "0\t0\tsrc/{old => new}.ts",
        "bogus",
        "3\t1\tsrc/auth/redirect.ts",
        "",
    ]
    .join("\n");
    assert_eq!(
        parse_numstat(&text),
        vec![
            "src/auth/redirect.ts",
            "docs/logo.png",
            "src/{old => new}.ts"
        ]
    );
    assert!(parse_numstat("").is_empty());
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
fn build_handoff_says_what_is_missing_instead_of_inventing_it() {
    let bare = HandoffInput {
        title: None,
        files: vec![],
        plan: None,
        check: None,
        output: String::new(),
        ..input()
    };
    let text = build_handoff(&bare);
    assert!(text.contains("Goal: (not captured, describe it here)"));
    assert!(text.contains("Files touched: none found"));
    assert!(text.contains("What's done: (not captured, describe it here)"));
    assert!(text.contains("What's left: (not captured, describe it here)"));
    assert!(text.contains("Last error: none seen"));
    assert!(!text.contains("Recent terminal output"));
}

#[test]
fn build_handoff_takes_the_last_error_from_the_output_when_no_check_failed() {
    let check = Some(HandoffCheck {
        kind: CheckKind::Build,
        ok: true,
        summary: None,
    });
    let output = "compiling\nError: cannot find module x\nretrying".to_string();
    let text = build_handoff(&HandoffInput {
        check,
        output,
        ..input()
    });
    assert!(text.contains("Last error: Error: cannot find module x"));
    assert!(
        text.contains("What's done: 4 of 6 plan steps done (Stabilise login). Last build: passed.")
    );
}

#[test]
fn build_handoff_reports_a_finished_plan_and_singular_wording() {
    let done = HandoffInput {
        plan: Some(HandoffPlan {
            title: None,
            done: 5,
            total: 5,
        }),
        check: None,
        ..input()
    };
    let text = build_handoff(&done);
    assert!(text.contains("What's done: 5 of 5 plan steps done."));
    assert!(text.contains("What's left: All plan steps are done."));
    let one = HandoffInput {
        plan: Some(HandoffPlan {
            title: None,
            done: 2,
            total: 3,
        }),
        ..input()
    };
    assert!(build_handoff(&one).contains("What's left: 1 plan step."));
}

#[test]
fn build_handoff_lists_at_most_thirty_files_and_strips_colours() {
    let files: Vec<String> = (0..35).map(|i| format!("src/file{i}.ts")).collect();
    let text = build_handoff(&HandoffInput {
        files,
        output: format!("{ESC}[32mgreen{ESC}[0m line"),
        ..input()
    });
    assert!(text.contains("Files touched (35):"));
    assert!(text.contains("- src/file29.ts"));
    assert!(!text.contains("- src/file30.ts"));
    assert!(text.contains("- and 5 more"));
    assert!(text.contains("green line"));
    assert!(!text.contains(ESC));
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
fn transcript_handoff_points_at_the_quoted_file_and_asks_for_a_summary() {
    let path = r"C:\Users\me\AppData\Roaming\dawsha\handoffs\billing-api-claude-20261020-120000.md";
    let base = TranscriptHandoffInput {
        from: Agent::Claude,
        project_name: "billing-api".into(),
        title: Some("Fix flaky login test".into()),
        files: vec!["README.md".into(), "tests/login.spec.ts".into()],
        plan: Some(HandoffPlan {
            title: Some("Stabilise login".into()),
            done: 3,
            total: 6,
        }),
        check: Some(HandoffCheck {
            kind: CheckKind::Test,
            ok: false,
            summary: Some("40 passed 1 failed".into()),
        }),
        output: "ok\nError: timeout waiting for #dashboard\n".into(),
        transcript_path: path.into(),
    };
    let text = build_transcript_handoff(&base);
    assert_eq!(
        text.lines().next(),
        Some(format!("Continue this task. First read the transcript file at \"{path}\". It is the full conversation of the previous Claude Code session in billing-api.").as_str())
    );
    assert!(text.contains("Goal: Fix flaky login test"));
    assert!(text.contains("Files touched (2):\n- README.md\n- tests/login.spec.ts"));
    assert!(text.contains("What's left: 3 plan steps."));
    assert!(text.contains("Last error: test failed: 40 passed 1 failed"));
    assert!(
        text.ends_with("summarise in a few lines where things stand, then continue from there.")
    );
    assert!(!text.contains("Recent terminal output"));
    let bare = TranscriptHandoffInput {
        title: None,
        files: vec![],
        plan: None,
        check: None,
        output: String::new(),
        ..base
    };
    let text = build_transcript_handoff(&bare);
    assert!(text.contains("Goal: (not captured, see the transcript)"));
    assert!(text.contains("Files touched: none found"));
    assert!(text.contains("What's left: (not captured, see the transcript)"));
    assert!(text.contains("Last error: none seen"));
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
fn a_transcript_request_checks_the_cut_when_present() {
    let ok = json!({ "projectId": "p", "agent": "agy", "sessionId": "abc", "cut": { "text": "hello", "laterSame": 2 } });
    let parsed = parse_handoff_request(&ok).expect("valid cut");
    assert_eq!(
        parsed.cut,
        Some(HandoffCut {
            text: "hello".into(),
            later_same: 2
        })
    );
    let bad_cuts = [
        json!(null),
        json!({ "text": "", "laterSame": 0 }),
        json!({ "text": "x", "laterSame": -1 }),
        json!({ "text": "x", "laterSame": 10001 }),
        json!({ "text": "x" }),
    ];
    for cut in bad_cuts {
        assert!(parse_handoff_request(
            &json!({ "projectId": "p", "agent": "agy", "sessionId": "abc", "cut": cut })
        )
        .is_none());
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
