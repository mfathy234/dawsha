use dawsha_status::prompt::{parse_permission_detail, PermissionOptionKind};
use dawsha_status::rules::{
    activity_state, detect_permission_prompt, detect_permission_prompt_with, explain_detection,
    validate_rule_overrides, AgentRule, Detection, DetectionOptions, Matcher, Region, RuleState,
    Screen,
};
use serde_json::json;
use std::time::{Duration, Instant};

const CODEX_BLOCKED: &str =
    "› fix the tests\nAllow command?\npress enter to confirm or esc to cancel";

fn enhanced() -> DetectionOptions {
    DetectionOptions::default()
}

fn plain() -> DetectionOptions {
    DetectionOptions {
        enhanced: false,
        ..DetectionOptions::default()
    }
}

fn explain(agent: &str, text: &str, options: &DetectionOptions) -> Option<Detection> {
    explain_detection(agent, Screen::new(text), options)
}

fn titled<'a>(text: &'a str, title: &'a str) -> Screen<'a> {
    Screen {
        text,
        title: Some(title),
    }
}

fn rule_id(detection: &Option<Detection>) -> Option<&str> {
    detection.as_ref().map(|found| found.rule_id.as_str())
}

#[test]
fn generic_callers_follow_the_configured_rules() {
    let trust = "Folder access\nTrust this folder?\nCodex can read, edit, and run files here\nTrust and continue";
    assert!(detect_permission_prompt_with(trust, None, &enhanced()));
    assert!(!detect_permission_prompt_with(trust, None, &plain()));
}

#[test]
fn busy_titles_are_working_unless_the_title_spinner_is_off() {
    for title in [
        "⠋ Working",
        "⣷ Testing",
        "◐ Thinking",
        "◑ Thinking",
        "◒ Thinking",
        "◓ Thinking",
    ] {
        for agent in ["claude", "codex"] {
            let found = explain_detection(agent, titled("", title), &enhanced());
            assert_eq!(
                found.map(|d| d.state),
                Some(RuleState::Working),
                "{agent} {title}"
            );
            let off = DetectionOptions {
                title_spinner: false,
                ..enhanced()
            };
            assert_eq!(
                explain_detection(agent, titled("", title), &off),
                None,
                "{agent} {title}"
            );
        }
    }
}

#[test]
fn explains_each_blocking_screen_with_its_rule() {
    let cases: [(&str, &str, &str); 10] = [
        ("claude", "MCP server \"github\" requests your input\nWhich repository?\n❯ Accept\n  Decline\nEsc to cancel", "mcp_elicitation"),
        ("claude", "Run a dynamic workflow?\n❯ Run\n  Cancel\nEsc to cancel", "dynamic_workflow"),
        ("claude", "──────────\nChoose the project\nEnter to select · ↑↓ to navigate · Esc to cancel", "blocked_form"),
        ("claude", "──────────\nReview your answers\nEnter to confirm · Esc to cancel", "blocked_form"),
        ("claude", "Bash command\nnpm test\nDo you want to proceed?\n❯ Yes\n  No\nEsc to cancel", "proceed"),
        ("codex", "> You are in C:\\work\\dawsha\nDo you trust the contents of this directory?", "trust_directory"),
        ("codex", "Folder access\nTrust this folder?\nCodex can read, edit, and run files here\nTrust and continue", "trust_directory"),
        ("codex", "Update available!\n1. Update now\n2. Skip until next version\nPress enter to continue", "startup_update"),
        ("codex", "Update available · 0.159\n1. Update now\nenter continue · esc skip", "startup_update"),
        ("codex", "› fix the tests\nAllow command?\npress enter to confirm or esc to cancel", "live_blocker"),
    ];
    for (agent, screen, id) in cases {
        let found = explain(agent, screen, &enhanced());
        assert_eq!(
            found.as_ref().map(|d| d.state),
            Some(RuleState::Blocked),
            "{id}"
        );
        assert_eq!(rule_id(&found), Some(format!("{agent}.{id}").as_str()));
        assert!(found.as_ref().is_some_and(|d| d.why.contains("matched")));
        assert!(
            detect_permission_prompt_with(screen, Some(agent), &enhanced()),
            "{id}"
        );
    }
}

#[test]
fn ignores_stale_codex_blockers_above_its_last_prompt() {
    let screen = "› earlier task\nWould you like to run this? Yes (y)\nAllow command?\n› new task\nAll done.\n› ";
    assert_ne!(
        explain("codex", screen, &enhanced()).map(|d| d.state),
        Some(RuleState::Blocked)
    );
}

#[test]
fn codex_timers_only_count_as_working_while_the_turn_is_open() {
    assert_ne!(
        activity_state(
            "codex",
            Screen::new("Working (2s • esc to interrupt)\n• Finished the task.\n› "),
            &enhanced()
        ),
        Some(RuleState::Working)
    );
    assert_eq!(
        activity_state(
            "codex",
            Screen::new("Working (2s • esc to interrupt)\n› "),
            &enhanced()
        ),
        Some(RuleState::Working)
    );
    assert_ne!(
        activity_state(
            "codex",
            Screen::new("Reconnect failed — check the endpoint, then relaunch (2s)\n› "),
            &enhanced()
        ),
        Some(RuleState::Working)
    );
}

#[test]
fn numbered_codex_approvals_above_a_newer_prompt_do_not_block() {
    assert!(!detect_permission_prompt_with(
        "› old task\nDo you want to proceed?\n1. Yes\n2. No\n› next task",
        Some("codex"),
        &enhanced()
    ));
}

#[test]
fn title_spinner_detection_is_independent_of_enhanced_rules() {
    let found = explain_detection("claude", titled("", "◒ Thinking"), &plain());
    assert_eq!(found.map(|d| d.state), Some(RuleState::Working));
}

#[test]
fn claude_live_activity_is_anchored_at_column_zero() {
    let state = |text: &str| activity_state("claude", Screen::new(text), &enhanced());
    assert_eq!(
        state("* Waiting for 2 background agents to finish"),
        Some(RuleState::Working)
    );
    assert_ne!(
        state("  * Waiting for 2 background agents to finish"),
        Some(RuleState::Working)
    );
    assert_eq!(
        state("* Processing · 2 MCP tasks still running"),
        Some(RuleState::Working)
    );
    assert_ne!(
        state("  * Processing · 2 MCP tasks still running"),
        Some(RuleState::Working)
    );
}

#[test]
fn legacy_detection_and_parsing_work_with_enhanced_rules_off() {
    let legacy = "Bash command\nnpm test\nDo you want to proceed?\n❯ 1. Yes\n  2. No";
    assert!(detect_permission_prompt_with(
        legacy,
        Some("claude"),
        &plain()
    ));
    assert!(detect_permission_prompt(legacy, "claude"));
    let detail = parse_permission_detail(legacy);
    assert_eq!(detail.tool, "Bash");
    assert_eq!(detail.target, "npm test");
    assert_eq!(
        detail
            .options
            .iter()
            .map(|o| (o.number, o.kind))
            .collect::<Vec<_>>(),
        vec![
            (1, PermissionOptionKind::Once),
            (2, PermissionOptionKind::Deny)
        ]
    );
}

#[test]
fn user_rules_replace_built_ins_by_id_and_respect_priority() {
    let overrides = validate_rule_overrides(&json!({ "rules": [{
        "agent": "codex", "id": "live_blocker", "state": "idle", "priority": 999, "region": "recent",
        "matchers": [{ "contains": "Apply this change" }]
    }] }))
    .expect("valid override");
    let options = DetectionOptions {
        overrides,
        ..enhanced()
    };
    let applied = explain("codex", "│ Apply this change", &options);
    assert_eq!(applied.map(|d| d.state), Some(RuleState::Idle));
    assert_ne!(
        rule_id(&explain("codex", CODEX_BLOCKED, &options)),
        Some("codex.live_blocker")
    );
}

#[test]
fn rejects_invalid_overrides_with_a_clear_reason() {
    let cases = [
        (json!({ "rules": "bad" }), "rules"),
        (json!({ "rules": [{ "agent": "shell" }] }), "agent"),
        (
            json!({ "rules": [{ "agent": "claude", "id": "x", "state": "blocked", "priority": 1, "region": "recent", "matchers": [{ "regex": "[" }] }] }),
            "regex",
        ),
        (
            json!({ "rules": [{ "agent": "claude", "id": "x", "state": "blocked", "priority": 1, "region": "recent", "matchers": [{}] }] }),
            "matcher",
        ),
    ];
    for (raw, reason) in cases {
        let error = validate_rule_overrides(&raw).expect_err("invalid override");
        assert!(
            error.to_lowercase().contains(reason),
            "{error} should mention {reason}"
        );
    }
}

#[test]
fn a_blocked_screen_beats_the_busy_title() {
    let cases = [
        (
            "claude",
            "Bash command\nnpm test\nDo you want to proceed?\n❯ Yes\n  No\nEsc to cancel",
            "proceed",
        ),
        (
            "claude",
            "Edit file\nWaiting for permission",
            "permission_footer",
        ),
        (
            "codex",
            "› fix the tests\nAllow command?\npress enter to confirm or esc to cancel",
            "live_blocker",
        ),
        (
            "codex",
            "› fix the tests\nApply the patch? [y/n]",
            "weak_blocker",
        ),
    ];
    for (agent, screen, id) in cases {
        let found = explain_detection(agent, titled(screen, "⠋ Working"), &enhanced());
        assert_eq!(
            found.as_ref().map(|d| d.state),
            Some(RuleState::Blocked),
            "{id}"
        );
        assert_eq!(rule_id(&found), Some(format!("{agent}.{id}").as_str()));
    }
}

#[test]
fn the_title_still_reports_working_when_nothing_is_blocked() {
    for agent in ["claude", "codex"] {
        assert_eq!(
            rule_id(&explain_detection(
                agent,
                titled("", "⠋ Working"),
                &enhanced()
            )),
            Some(format!("{agent}.title_working").as_str())
        );
        assert_eq!(
            activity_state(agent, titled("❯ ", "⠋ Working"), &enhanced()),
            Some(RuleState::Working)
        );
    }
}

#[test]
fn stays_fast_on_a_prompt_with_space_padded_rows() {
    let padded = vec![" ".repeat(900); 24].join("\n");
    let screens = [
        format!("{padded}\n│ Do you want to proceed?\n❯ 1. Yes"),
        format!("─────\n{padded}\nMCP server \"x\" requests your input\n{padded}\n  Accept\nesc to cancel"),
        " ".repeat(24_000),
    ];
    for text in &screens {
        let took = fastest_of_three(|| {
            explain("claude", text, &enhanced());
        });
        assert!(took < Duration::from_millis(200));
    }
    assert_eq!(
        rule_id(&explain("claude", &screens[0], &enhanced())),
        Some("claude.proceed")
    );
    assert_eq!(
        rule_id(&explain("claude", &screens[1], &enhanced())),
        Some("claude.mcp_elicitation")
    );
}

#[test]
fn agy_approvals_block_and_the_idle_prompt_does_not() {
    let ask = [
        "Run this command?",
        "npm install left-pad",
        "> Yes, allow once",
        "  Yes, allow for this task",
        "  No, deny",
        "",
        "  ↑/↓ Navigate · enter Confirm",
    ]
    .join("\n");
    let idle = [
        "──────",
        "> ",
        "──────",
        "? for shortcuts      auto · Gemini 4 Hydrogen · high",
    ]
    .join("\n");
    assert!(detect_permission_prompt_with(
        &ask,
        Some("agy"),
        &enhanced()
    ));
    assert!(!detect_permission_prompt_with(
        &idle,
        Some("agy"),
        &enhanced()
    ));
    let detail = parse_permission_detail(&ask);
    assert_eq!(
        (detail.tool.as_str(), detail.target.as_str()),
        ("Bash", "npm install left-pad")
    );
}

#[test]
fn an_unknown_or_shell_agent_has_no_detection() {
    assert_eq!(
        explain("shell", "Do you want to proceed?\n1. Yes", &enhanced()),
        None
    );
    assert!(!detect_permission_prompt(
        "Do you want to proceed?\n1. Yes",
        "shell"
    ));
}

#[test]
fn memo_returns_the_same_detection_for_an_identical_screen() {
    let first = explain("codex", CODEX_BLOCKED, &enhanced());
    assert_eq!(first.as_ref().map(|d| d.state), Some(RuleState::Blocked));
    assert_eq!(explain("codex", CODEX_BLOCKED, &enhanced()), first);
}

#[test]
fn memo_does_not_reuse_a_detection_across_titles_or_options() {
    assert_eq!(
        explain_detection("codex", titled("", "⠋ Working"), &enhanced()).map(|d| d.state),
        Some(RuleState::Working)
    );
    let off = DetectionOptions {
        title_spinner: false,
        ..enhanced()
    };
    assert_eq!(
        explain_detection("codex", titled("", "⠋ Working"), &off),
        None
    );
    assert_eq!(
        explain_detection("codex", titled("", "idle"), &enhanced()),
        None
    );
}

#[test]
fn memo_keeps_answering_correctly_after_more_than_64_screens() {
    for i in 0..100 {
        explain("codex", &format!("screen {i}"), &enhanced());
    }
    assert_eq!(
        rule_id(&explain("codex", CODEX_BLOCKED, &enhanced())),
        Some("codex.live_blocker")
    );
}

#[test]
fn still_finds_a_prompt_below_a_huge_wrapped_line() {
    let screen = format!("{}\n{CODEX_BLOCKED}", "x".repeat(100_000));
    assert_eq!(
        rule_id(&explain("codex", &screen, &enhanced())),
        Some("codex.live_blocker")
    );
}

#[test]
#[ignore = "timing-dependent: needs a matcher slower than 100 ms, which a fast machine or release build may not produce"]
fn a_rule_over_its_time_budget_is_disabled_and_gives_no_match() {
    let backtracking = || Matcher {
        not: Some(Box::new(Matcher {
            regex: Some(r"^(a+)+\1c".to_string()),
            flags: Some("m".to_string()),
            ..Matcher::default()
        })),
        ..Matcher::default()
    };
    let slow = AgentRule {
        agent: "codex".to_string(),
        id: "budget_probe".to_string(),
        state: RuleState::Blocked,
        priority: 2000,
        region: Region::Recent,
        anchor: None,
        matchers: (0..4).map(|_| backtracking()).collect(),
    };
    let options = DetectionOptions {
        overrides: vec![slow],
        ..enhanced()
    };
    let screen = format!("{}b", "a".repeat(26));
    // A rule is switched off after three slow runs in a row.
    for n in 0..3 {
        assert_eq!(
            explain("codex", &format!("{screen}{}", " ".repeat(n)), &options),
            None
        );
    }
    let took = fastest_of_three(|| {
        assert_eq!(explain("codex", &format!("{screen}\n"), &options), None);
    });
    assert!(took < Duration::from_millis(50));
}

fn fill(unit: &str) -> String {
    unit.repeat(24_000 / unit.chars().count() + 1)
        .chars()
        .take(24_000)
        .collect()
}

fn indented(status: &str, indent: usize, last: &str) -> String {
    let mut lines = vec![status.to_string()];
    lines.extend((0..10).map(|i| format!("{}output line {i}", " ".repeat(indent))));
    lines.push(last.to_string());
    lines.join("\n")
}

fn perf_inputs() -> Vec<(String, String)> {
    let mut inputs = vec![
        ("spacePadding".to_string(), fill(" ")),
        (
            "spacePaddingThenText".to_string(),
            format!("{}x", fill(" ")),
        ),
        ("boxDrawing".to_string(), fill("─")),
        (
            "boxRows".to_string(),
            fill(&format!("│{}│\n", " ".repeat(100))),
        ),
        ("oneHugeLine".to_string(), fill("lorem ipsum (1s dolor ")),
        ("repeatedStatus".to_string(), fill("Working (1s)\n \n")),
        (
            "indentedBlankTail".to_string(),
            indented("• Working (12s)", 8, "        "),
        ),
    ];
    let mixed: Vec<String> = std::iter::once("• Working (12s)".to_string())
        .chain((0..30).map(|i| {
            format!(
                "{}{}",
                " ".repeat((i * 7) % 40),
                if i % 3 != 0 {
                    format!("row {i}")
                } else {
                    String::new()
                }
            )
        }))
        .chain(std::iter::once("Summary".to_string()))
        .collect();
    inputs.push(("mixedIndents".to_string(), mixed.join("\n")));
    for (s, status) in [
        "• Working (12s)",
        "Thinking… (12s • esc to interrupt)",
        "* Running… (12s · 1 MCP task still running)",
    ]
    .iter()
    .enumerate()
    {
        for indent in [4, 8, 40] {
            inputs.push((
                format!("status{s}Indent{indent}"),
                indented(status, indent, "Summary"),
            ));
        }
    }
    let spinner_then_padded = [
        format!(
            "✻ Waiting for 3 background agents to finish{}",
            " ".repeat(160)
        ),
        format!(
            "{}● Agent \"Chat diagrams\" is waiting on its own background work · 8m 37s{}",
            " ".repeat(200),
            " ".repeat(140)
        ),
        format!(
            "{}● The other two workers are still going.{}",
            " ".repeat(200),
            " ".repeat(170)
        ),
        format!(
            "{}✻ Waiting for 2 background agents to finish",
            " ".repeat(190)
        ),
        String::new(),
        format!(
            "{} ⏵⏵ bypass permissions on · 4 background tasks · ↓ to manage",
            "─".repeat(1000)
        ),
        "  ● main".to_string(),
        "  ◯ worker  waiting on 2 shells · Chat diagrams · since 9:13 PM".to_string(),
    ]
    .join("\n");
    inputs.push(("spinnerThenPaddedRows".to_string(), spinner_then_padded));
    inputs
}

#[test]
fn detection_stays_under_budget_on_pathological_screens() {
    for agent in ["claude", "codex"] {
        explain(agent, "warm the compiled patterns", &enhanced());
        for (name, text) in perf_inputs() {
            let took = fastest_of_three(|| {
                explain_detection(agent, titled(&text, ""), &enhanced());
                explain(agent, &text, &plain());
            });
            assert!(took < Duration::from_millis(50), "{agent} on {name}");
        }
    }
}

#[test]
fn regions_parse_and_print_like_rule_files() {
    assert_eq!(
        Region::parse("bottomLines(24)"),
        Some(Region::BottomLines(24))
    );
    assert_eq!(Region::parse("bottomLines(0)"), None);
    assert_eq!(Region::parse("bottomLines(1000)"), None);
    assert_eq!(Region::BottomLines(3).to_string(), "bottomLines(3)");
    assert_eq!(Region::AfterLastRule.to_string(), "afterLastRule");
}

/// The fastest of three runs: a pattern that is really slow is slow every time, while one run
/// delayed by a busy machine (other tests running in parallel) is not.
fn fastest_of_three(mut run: impl FnMut()) -> Duration {
    (0..3)
        .map(|_| {
            let started = Instant::now();
            run();
            started.elapsed()
        })
        .min()
        .unwrap_or_default()
}
