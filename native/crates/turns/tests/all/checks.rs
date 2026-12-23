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
fn sanitize_drops_unknown_projects_empty_lists_and_junk() {
    let raw = json!({ "gone": { "commandIds": ["a"] }, "p1": { "commandIds": [] }, "p2": { "commandIds": [1, "", "x\u{0}y"] }, "p3": "no" });
    assert!(sanitize_turn_checks(&raw, &["p1", "p2", "p3"]).is_empty());
    assert!(sanitize_turn_checks(&json!(null), &["p1"]).is_empty());
    assert!(sanitize_turn_checks(&json!([]), &["p1"]).is_empty());
}
