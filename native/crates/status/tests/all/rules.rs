use dawsha_status::prompt::parse_permission_detail;
use dawsha_status::rules::{
    activity_state, detect_permission_prompt_with, explain_detection, validate_rule_overrides,
    Detection, DetectionOptions, RuleState, Screen,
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
fn explains_each_blocking_screen_with_its_rule() {
    let cases: [(&str, &str, &str); 12] = [
        ("claude", "MCP server \"github\" requests your input\nWhich repository?\n❯ Accept\n  Decline\nEsc to cancel", "mcp_elicitation"),
        ("claude", "Run a dynamic workflow?\n❯ Run\n  Cancel\nEsc to cancel", "dynamic_workflow"),
        ("claude", "──────────\nChoose the project\nEnter to select · ↑↓ to navigate · Esc to cancel", "blocked_form"),
        ("claude", "❯ ask me\n\n──────────\n  Ask · Colour\n\n  Which colour do you like best?\n  ❯ 1. Red\n       Choose red as your favourite colour\n    2. Blue\n       Choose blue as your favourite colour\n    3. Type something else\n\n  enter to select · esc to cancel", "blocked_form"),
        ("claude", "──────────\nReview your answers\nEnter to confirm · Esc to cancel", "blocked_form"),
        ("claude", "──────────\n  This session belongs to another account\n\n  ❯ Exit Claude Code\n    Change login\n    Copy to me@example.com and continue\n\n  enter to confirm · esc to exit", "blocked_form"),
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
fn claude_waits_for_its_helpers_even_when_it_lists_them_under_the_prompt() {
    let line = "─".repeat(60);
    let screen = |above: &str| {
        let list = (1..=6)
            .map(|n| format!("  ◯ worker-{n}  Reading files   57s · ↓ 43.5k tokens"))
            .collect::<Vec<_>>()
            .join("\n");
        format!("● It works in the background.\n\n{above}\n\n{line}\n❯ \n{line}\n  ● main   ✻ claude  Haiku\n  ⏵⏵ auto mode on (shift+tab to cycle) · ↓ to manage\n\n  ● main\n{list}\n")
    };
    let state = |text: &str| activity_state("claude", Screen::new(text), &enhanced());
    let waits = "✻ Waiting for 1 background agent to finish";
    assert_eq!(state(&screen(waits)), Some(RuleState::Working));
    // Once something newer stands between it and the prompt, it is over.
    let over = format!("{waits}\n\n● All done.\n\n✻ Cogitated for 43s");
    assert_ne!(state(&screen(&over)), Some(RuleState::Working));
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
fn codex_works_above_a_message_box_with_lines_round_it() {
    // As Codex 0.180 draws it.
    let line = "─".repeat(70);
    let composer = format!(
        "\n\n{line}\n› Ask Codex to do anything\n{line}\n  GPT-6 Luna low ·\n  C:\\shop\n  ← for agents · ? for shortcuts"
    );
    let state = |above: &str| {
        let screen = format!("› List the files\n\n{above}{composer}");
        explain_detection("codex", Screen::new(&screen), &enhanced()).map(|d| d.state)
    };
    for status in [
        "• Working (0s • esc to interrupt)",
        "• Working (3s • esc to interrupt) · Running hook",
    ] {
        assert_eq!(state(status), Some(RuleState::Working), "{status}");
    }
    for still in [
        "• Working (3s • esc to interrupt)\n\n• Done.",
        "• Working (3s • esc to interrupt)\n\n─ Worked for 3s ─────",
        "■ You’ve hit your usage limit.",
    ] {
        assert_ne!(state(still), Some(RuleState::Working), "{still}");
    }
}

#[test]
fn codex_works_in_a_narrow_pane_beside_its_helpers_and_under_a_long_queue() {
    let composer =
        "\n\n\n› Ask Codex to do anything\n\n  gpt-test default · C:\\shop\n  ? for shortcuts";
    let beside = |left: &str| {
        left.split('\n')
            .zip(
                [
                    "reviewer  ×",
                    "",
                    "• Read a file",
                    "",
                    "",
                    "",
                    "",
                    "↑/↓ read",
                ]
                .iter()
                .cycle(),
            )
            .map(|(line, side)| format!("{line:<60}│ {side}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let queue = (0..14).fold(
        String::from("\n\n• Queued follow-up inputs"),
        |text, n| format!("{text}\n  ↳ follow-up {n}"),
    );
    let status = "• Working (1m 02s • esc to interrupt)";
    let working = [
        format!("• Read the plan\n\n• Working (12s • esc to interr…{composer}"),
        format!("• Working (3s • e…{composer}"),
        format!("• Waiting for background terminal (8s • esc to …\n  └ cargo test…{composer}"),
        format!("• Working{composer}"),
        format!("{status}{queue}{composer}"),
        beside(&format!(
            "• Waiting for 2 agents\n  └ Robie [explorer]\n\n{status}{composer}"
        )),
    ];
    for screen in &working {
        let found = explain_detection("codex", Screen::new(screen), &enhanced());
        assert_eq!(found.map(|d| d.state), Some(RuleState::Working), "{screen}");
    }
    let still = [
        format!("• Working (12s • esc to interr…\n\n• Done.{composer}"),
        format!("• Working\n\n• The tests pass.{composer}"),
        beside(&format!("{status}\n\n• Done.{composer}")),
        beside(&format!("• Done.{composer}")),
    ];
    for screen in &still {
        let found = explain_detection("codex", Screen::new(screen), &enhanced());
        assert_ne!(found.map(|d| d.state), Some(RuleState::Working), "{screen}");
    }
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
