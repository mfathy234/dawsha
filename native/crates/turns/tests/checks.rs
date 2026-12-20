use dawsha_turns::checks::*;
use serde_json::json;

fn result(status: CheckStatus) -> CheckResult {
    CheckResult {
        command_id: "npm:test".to_string(),
        display: "npm test".to_string(),
        status,
        exit_code: Some(1),
        seconds: 38.0,
        counts: String::new(),
        excerpt: String::new(),
        output: String::new(),
    }
}

#[test]
fn counts_come_from_vitest_jest_and_dotnet() {
    assert_eq!(
        failure_counts(
            " Test Files  1 failed | 9 passed (10)\n      Tests  2 failed | 146 passed (148)"
        ),
        "2 of 148 failed"
    );
    assert_eq!(
        failure_counts("Tests:       2 failed, 146 passed, 148 total\nTime: 3 s"),
        "2 of 148 failed"
    );
    assert_eq!(
        failure_counts(
            "Failed!  - Failed:     2, Passed:   146, Skipped:     0, Total:   148, Duration: 5 s"
        ),
        "2 of 148 failed"
    );
}

#[test]
fn counts_ignore_colour_and_passing_summaries() {
    assert_eq!(
        failure_counts("\u{1b}[31mTests  1 failed | 4 passed (5)\u{1b}[39m"),
        "1 of 5 failed"
    );
    assert_eq!(failure_counts("Tests  24 passed (24)"), "");
    assert_eq!(
        failure_counts("Passed!  - Failed:     0, Passed:   146, Skipped:     0, Total:   146"),
        ""
    );
    assert_eq!(failure_counts("something else"), "");
    assert_eq!(failure_counts(""), "");
}

#[test]
fn excerpt_starts_at_the_first_failure_marker() {
    let output = [
        "> test",
        "",
        "RUN  v1",
        "  ✓ ok",
        "  ✕ parseDate › keeps an explicit offset",
        "    Expected: 08:00",
        "    Received: 10:00",
        "more",
    ]
    .join("\n");
    let lines: Vec<String> = failure_excerpt(&output)
        .split('\n')
        .map(str::to_string)
        .collect();
    assert_eq!(
        lines,
        [
            "  ✕ parseDate › keeps an explicit offset",
            "    Expected: 08:00",
            "    Received: 10:00",
            "more"
        ]
    );
}

#[test]
fn excerpt_shows_the_last_lines_when_nothing_looks_like_a_failure() {
    let output: Vec<String> = (0..20).map(|i| format!("line {i}")).collect();
    let lines: Vec<String> = failure_excerpt(&output.join("\n"))
        .split('\n')
        .map(str::to_string)
        .collect();
    assert_eq!(lines.len(), 6);
    assert_eq!(lines[5], "line 19");
}

#[test]
fn excerpt_clips_long_lines_and_strips_colour() {
    let long = format!("\u{1b}[31mError: {}\u{1b}[0m", "x".repeat(400));
    assert!(failure_excerpt(&long).chars().count() < 170);
}

#[test]
fn excerpt_handles_empty_and_arabic_output() {
    assert_eq!(failure_excerpt(""), "");
    let arabic = "فشل الاختبار\n✕ يتحقق من التاريخ";
    assert!(failure_excerpt(arabic).contains("✕ يتحقق من التاريخ"));
}

#[test]
fn seconds_are_formatted_for_the_row() {
    assert_eq!(format_seconds(6.0), "6s");
    assert_eq!(format_seconds(72.0), "1m 12s");
    assert_eq!(format_seconds(125.4), "2m 05s");
    assert_eq!(format_seconds(-3.0), "0s");
}

#[test]
fn status_text_says_what_each_state_is() {
    assert_eq!(
        status_text(&CheckResult {
            status: CheckStatus::Running,
            ..result(CheckStatus::Running)
        }),
        "running…"
    );
    assert_eq!(status_text(&result(CheckStatus::Queued)), "waiting");
    let passed = CheckResult {
        exit_code: Some(0),
        seconds: 6.0,
        ..result(CheckStatus::Passed)
    };
    assert_eq!(status_text(&passed), "passed · 6s");
    assert_eq!(
        status_text(&CheckResult {
            counts: "2 of 148 failed".into(),
            ..result(CheckStatus::Failed)
        }),
        "2 of 148 failed · 38s"
    );
    assert_eq!(
        status_text(&CheckResult {
            exit_code: Some(2),
            ..result(CheckStatus::Failed)
        }),
        "failed, exit 2 · 38s"
    );
    assert_eq!(
        status_text(&CheckResult {
            exit_code: None,
            ..result(CheckStatus::Failed)
        }),
        "could not run · 38s"
    );
}

#[test]
fn checks_are_finished_only_when_all_passed_or_failed() {
    assert!(!checks_finished(&[]));
    assert!(!checks_finished(&[
        result(CheckStatus::Failed),
        result(CheckStatus::Running)
    ]));
    assert!(checks_finished(&[
        result(CheckStatus::Failed),
        result(CheckStatus::Passed)
    ]));
}

#[test]
fn failure_message_lists_only_failed_checks_with_their_lines() {
    let lint = CheckResult {
        display: "npm run lint".into(),
        ..result(CheckStatus::Passed)
    };
    let test = CheckResult {
        counts: "2 of 148 failed".into(),
        excerpt: "✕ a › b".into(),
        ..result(CheckStatus::Failed)
    };
    let text = failure_message(&[lint, test]);
    assert!(text.starts_with(CHECKS_MESSAGE_PREFIX));
    assert!(text.contains("npm test: 2 of 148 failed\n✕ a › b"));
    assert!(!text.contains("npm run lint"));
    assert!(text.ends_with("Please fix them."));
    assert!(is_failure_message(&text));
    assert!(!is_failure_message("please fix it"));
    assert!(is_failure_message(
        "   These checks failed after your last reply"
    ));
}

#[test]
fn failure_message_falls_back_to_failed_without_counts() {
    let text = failure_message(&[result(CheckStatus::Failed)]);
    assert!(text.contains("npm test: failed"));
}

#[test]
fn auto_send_goes_out_at_most_twice_in_a_row_and_only_when_allowed() {
    let on = TurnChecksConfig {
        command_ids: vec!["a".into()],
        auto_send: true,
    };
    assert!(should_auto_send(Some(&on), 1, 0));
    assert!(should_auto_send(Some(&on), 1, 1));
    assert!(!should_auto_send(Some(&on), 1, 2));
    assert!(!should_auto_send(Some(&on), 0, 0));
    let off = TurnChecksConfig {
        auto_send: false,
        ..on.clone()
    };
    assert!(!should_auto_send(Some(&off), 1, 0));
    assert!(!should_auto_send(None, 1, 0));
}

#[test]
fn sanitize_keeps_well_formed_entries_for_known_projects() {
    let raw = json!({ "p1": { "commandIds": ["a", "a", "b"], "autoSend": true }, "p2": { "commandIds": ["c"] } });
    let out = sanitize_turn_checks(&raw, &["p1", "p2"]);
    assert_eq!(
        out["p1"],
        TurnChecksConfig {
            command_ids: vec!["a".into(), "b".into()],
            auto_send: true
        }
    );
    assert_eq!(
        out["p2"],
        TurnChecksConfig {
            command_ids: vec!["c".into()],
            auto_send: false
        }
    );
    assert_eq!(out.len(), 2);
}

#[test]
fn sanitize_drops_unknown_projects_empty_lists_and_junk() {
    let raw = json!({ "gone": { "commandIds": ["a"] }, "p1": { "commandIds": [] }, "p2": { "commandIds": [1, "", "x\u{0}y"] }, "p3": "no" });
    assert!(sanitize_turn_checks(&raw, &["p1", "p2", "p3"]).is_empty());
    assert!(sanitize_turn_checks(&json!(null), &["p1"]).is_empty());
    assert!(sanitize_turn_checks(&json!([]), &["p1"]).is_empty());
}

#[test]
fn sanitize_keeps_at_most_eight_commands_and_drops_overlong_ids() {
    let ids: Vec<String> = (0..12).map(|i| format!("c{i}")).collect();
    let raw = json!({ "p1": { "commandIds": ids } });
    assert_eq!(
        sanitize_turn_checks(&raw, &["p1"])["p1"].command_ids.len(),
        8
    );
    let long = "y".repeat(513);
    let raw = json!({ "p1": { "commandIds": [long, "ok"] } });
    assert_eq!(
        sanitize_turn_checks(&raw, &["p1"])["p1"].command_ids,
        vec!["ok".to_string()]
    );
}
