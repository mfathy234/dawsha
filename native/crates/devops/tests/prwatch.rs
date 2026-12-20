//! Port of the Electron prWatch tests: gh watch parsing, phases, lines, logs, merge and tidy rules, notices.

mod support;

use dawsha_devops::pr::parse_merge_command;
use dawsha_devops::watch::worth_looking;
use dawsha_devops::watch::{
    parse_watched_pr, poll_delay_ms, should_auto_fix, should_merge, should_tidy, tidy_is_strict,
    WatchState,
};
use dawsha_devops::watch_text::{
    find_pr_url, fix_ci_message, pr_line, pr_notice, tidy_note, trim_failed_log_default, FixLog,
};
use serde_json::{json, Value};
use support::SHA;

fn run(name: &str, conclusion: &str, url: Option<&str>) -> Value {
    let default_url = format!("https://github.com/o/r/actions/runs/{}1/job/2", name.len());
    json!({ "__typename": "CheckRun", "name": name, "workflowName": "CI", "status": "COMPLETED", "conclusion": conclusion, "detailsUrl": url.map_or(default_url, str::to_owned) })
}

fn pr_json(over: &[(&str, Value)]) -> String {
    let mut value = json!({ "number": 34, "title": "Add it", "url": "https://github.com/o/r/pull/34", "state": "OPEN", "isDraft": false, "mergeStateStatus": "CLEAN", "reviewDecision": "", "headRefOid": SHA, "headRefName": "feature/x", "baseRefName": "main", "statusCheckRollup": [run("build", "SUCCESS", None)] });
    for (key, item) in over {
        value[*key] = item.clone();
    }
    value.to_string()
}

fn read(over: &[(&str, Value)]) -> WatchState {
    parse_watched_pr(&pr_json(over)).expect("watch state")
}

#[test]
fn reads_every_phase_from_gh_json() {
    assert_eq!(read(&[]).phase, "ready");
    let running = read(&[(
        "statusCheckRollup",
        json!([run("build", "SUCCESS", None), { "__typename": "CheckRun", "name": "lint", "status": "IN_PROGRESS", "conclusion": "" }]),
    )]);
    assert_eq!(running.phase, "running");
    let failed = read(&[(
        "statusCheckRollup",
        json!([
            run("build", "FAILURE", None),
            run("lint", "FAILURE", None),
            run("t", "SUCCESS", None)
        ]),
    )]);
    assert_eq!(
        (failed.phase.as_str(), failed.failed_count, failed.passed),
        ("failed", 2, 1)
    );
    let error = read(&[(
        "statusCheckRollup",
        json!([{ "__typename": "StatusContext", "context": "ci/x", "state": "ERROR", "targetUrl": "" }]),
    )]);
    assert_eq!(error.phase, "failed");
    let pending = read(&[(
        "statusCheckRollup",
        json!([{ "__typename": "StatusContext", "context": "ci/x", "state": "PENDING" }]),
    )]);
    assert_eq!(pending.phase, "running");
    assert_eq!(read(&[("state", json!("MERGED"))]).phase, "merged");
    assert_eq!(read(&[("state", json!("CLOSED"))]).phase, "closed");
    assert_eq!(read(&[("isDraft", json!(true))]).phase, "draft");
    assert_eq!(
        read(&[("mergeStateStatus", json!("DIRTY"))]).phase,
        "conflicts"
    );
    assert_eq!(
        read(&[
            ("mergeStateStatus", json!("BLOCKED")),
            ("reviewDecision", json!("REVIEW_REQUIRED"))
        ])
        .phase,
        "waiting"
    );
    assert_eq!(read(&[("statusCheckRollup", json!([]))]).phase, "ready");
}

#[test]
fn keeps_the_run_id_of_a_failed_check_and_ignores_skipped_ones() {
    let state = read(&[(
        "statusCheckRollup",
        json!([
            run(
                "build",
                "FAILURE",
                Some("https://github.com/o/r/actions/runs/98765/job/1")
            ),
            run("skip", "SKIPPED", None)
        ]),
    )]);
    assert_eq!(state.failed[0].name, "build");
    assert_eq!(state.failed[0].run_id, "98765");
    assert_eq!(state.phase, "failed");
    assert_eq!(parse_watched_pr("nope"), None);
    assert_eq!(parse_watched_pr(r#"{"number":"x"}"#), None);
}

#[test]
fn pr_line_words_each_state() {
    let queued = read(&[(
        "statusCheckRollup",
        json!([{ "__typename": "CheckRun", "status": "QUEUED", "name": "a" }]),
    )]);
    assert_eq!(pr_line(&queued), "PR #34: checks running");
    let failing = read(&[(
        "statusCheckRollup",
        json!([run("a", "FAILURE", None), run("bb", "FAILURE", None)]),
    )]);
    assert_eq!(pr_line(&failing), "PR #34: checks failed (2)");
    assert_eq!(pr_line(&read(&[])), "PR #34: ready to merge");
    assert_eq!(
        pr_line(&read(&[("state", json!("MERGED"))])),
        "PR #34: merged"
    );
    assert_eq!(
        pr_line(&read(&[("state", json!("CLOSED"))])),
        "PR #34: closed"
    );
    let changes = read(&[
        ("mergeStateStatus", json!("BLOCKED")),
        ("reviewDecision", json!("CHANGES_REQUESTED")),
    ]);
    assert_eq!(pr_line(&changes), "PR #34: changes requested");
    assert_eq!(
        pr_line(&read(&[("mergeStateStatus", json!("BLOCKED"))])),
        "PR #34: waiting for review"
    );
}

#[test]
fn find_pr_url_takes_the_newest_link() {
    assert_eq!(
        find_pr_url("see https://github.com/o/r/pull/7\nthen https://github.com/o/r/pull/9 done"),
        Some((9, "https://github.com/o/r/pull/9".to_owned()))
    );
    assert_eq!(
        find_pr_url("https://dev.azure.com/org/p/_git/r/pullrequest/12").map(|(n, _)| n),
        Some(12)
    );
    assert_eq!(find_pr_url("nothing here"), None);
}

#[test]
fn poll_delay_is_60s_visible_and_backs_off_to_a_cap() {
    assert_eq!(poll_delay_ms(true, 0), 60_000);
    assert_eq!(poll_delay_ms(false, 0), 300_000);
    assert_eq!(poll_delay_ms(true, 2), 240_000);
    assert_eq!(poll_delay_ms(true, 20), 600_000);
}

#[test]
fn trim_failed_log_keeps_failure_lines_without_colours_or_stamps() {
    let mut lines =
        vec!["build\tTest\t2026-01-01T10:00:00.0000000Z \u{1b}[31mstarting\u{1b}[0m".to_owned()];
    lines.extend(
        (0..100).map(|i| format!("build\tTest\t2026-01-01T10:00:01.0000000Z noise line {i}")),
    );
    lines.push("build\tTest\t2026-01-01T10:00:02.0000000Z FAIL tests/a.test.ts".into());
    lines.push("build\tTest\t2026-01-01T10:00:02.0000000Z   expected 1 to be 2".into());
    lines.push("build\tTest\t2026-01-01T10:00:03.0000000Z done".into());
    let out = trim_failed_log_default(&lines.join("\n"));
    assert!(out.contains("FAIL tests/a.test.ts"));
    assert!(out.contains("expected 1 to be 2"));
    assert!(!out.contains("2026-01-01"));
    assert!(!out.contains('\u{1b}'));
    assert!(!out.contains("noise line 5"));
    assert!(out.lines().count() <= 40);
}

#[test]
fn trim_failed_log_falls_back_to_last_lines_and_caps_size() {
    let plain: Vec<String> = (0..200).map(|i| format!("line {i}")).collect();
    assert_eq!(
        trim_failed_log_default(&plain.join("\n")).lines().count(),
        40
    );
    assert!(trim_failed_log_default(&"x".repeat(10_000)).chars().count() <= 2503);
    assert_eq!(trim_failed_log_default(""), "");
}

#[test]
fn fix_ci_message_lists_each_check() {
    let text = fix_ci_message(
        34,
        &[
            FixLog {
                check: "CI / build".into(),
                log: "FAIL a".into(),
            },
            FixLog {
                check: "CI / lint".into(),
                log: String::new(),
            },
        ],
    );
    assert!(text.starts_with("CI failed on PR #34: CI / build: FAIL a"));
    assert!(text.contains("CI / lint: no log was available."));
    assert!(text.ends_with("Fix it and push."));
}

#[test]
fn auto_fix_fires_once_per_failing_commit() {
    let failed = read(&[("statusCheckRollup", json!([run("build", "FAILURE", None)]))]);
    assert!(should_auto_fix(true, &failed, None));
    assert!(!should_auto_fix(true, &failed, Some(SHA)));
    let mut newer = failed.clone();
    newer.head_sha = "b".repeat(40);
    assert!(should_auto_fix(true, &newer, Some(SHA)));
    assert!(!should_auto_fix(false, &failed, None));
    let mut running = failed.clone();
    running.pending = 1;
    assert!(!should_auto_fix(true, &running, None));
    assert!(!should_auto_fix(true, &read(&[]), None));
}

#[test]
fn merge_command_becomes_gh_arguments() {
    assert_eq!(
        parse_merge_command("", 34, SHA),
        Ok((
            vec![
                "pr".into(),
                "merge".into(),
                "34".into(),
                "--squash".into(),
                format!("--match-head-commit={SHA}")
            ],
            false
        ))
    );
    assert_eq!(
        parse_merge_command("gh pr merge <n> --squash --admin", 34, SHA).map(|(_, admin)| admin),
        Ok(true)
    );
    assert_eq!(
        parse_merge_command("gh pr merge --squash", 5, ""),
        Ok((
            vec!["pr".into(), "merge".into(), "5".into(), "--squash".into()],
            false
        ))
    );
}

#[test]
fn merge_command_refuses_anything_that_is_not_a_plain_gh_pr_merge() {
    for bad in [
        "rm -rf /",
        "gh pr merge <n> --squash; rm x",
        "gh pr merge <n> $(x)",
        "gh pr merge 9 --squash",
        "gh pr merge <n> --repo a/b",
        "gh pr merge <n> --repo=a/b",
        "gh pr merge <n> -Rowner/repo",
        "gh pr merge <n> -R owner/repo",
        "gh pr close <n>",
    ] {
        assert!(parse_merge_command(bad, 34, SHA).is_err(), "{bad}");
    }
}

#[test]
fn merges_when_ready_and_a_blocked_review_only_with_admin() {
    let ready = read(&[]);
    assert!(should_merge(true, &ready, false, None));
    assert!(!should_merge(false, &ready, false, None));
    assert!(!should_merge(true, &ready, false, Some(SHA)));
    let blocked = read(&[
        ("mergeStateStatus", json!("BLOCKED")),
        ("reviewDecision", json!("REVIEW_REQUIRED")),
    ]);
    assert!(!should_merge(true, &blocked, false, None));
    assert!(should_merge(true, &blocked, true, None));
    assert!(!should_merge(
        true,
        &read(&[("statusCheckRollup", json!([run("a", "FAILURE", None)]))]),
        true,
        None
    ));
    assert!(!should_merge(
        true,
        &read(&[("state", json!("MERGED"))]),
        true,
        None
    ));
}

#[test]
fn tidies_a_merged_or_closed_pull_request_only_when_asked() {
    assert!(should_tidy(true, &read(&[("state", json!("MERGED"))])));
    assert!(should_tidy(true, &read(&[("state", json!("CLOSED"))])));
    assert!(!should_tidy(true, &read(&[])));
    assert!(!should_tidy(false, &read(&[("state", json!("MERGED"))])));
    assert!(tidy_is_strict(false));
    assert!(!tidy_is_strict(true));
    assert_eq!(
        tidy_note(&read(&[("state", json!("MERGED"))])),
        "Merged as PR #34"
    );
}

#[test]
fn notifies_on_failed_ready_and_merged_once_per_change() {
    let failed = read(&[("statusCheckRollup", json!([run("build", "FAILURE", None)]))]);
    assert_eq!(
        pr_notice(Some("running"), &failed).map(|n| n.title),
        Some("Checks failed on PR #34".to_owned())
    );
    assert_eq!(
        pr_notice(Some("running"), &read(&[])).map(|n| n.title),
        Some("PR #34 is ready to merge".to_owned())
    );
    assert_eq!(
        pr_notice(Some("ready"), &read(&[("state", json!("MERGED"))])).map(|n| n.title),
        Some("PR #34 was merged".to_owned())
    );
    assert_eq!(pr_notice(Some("ready"), &read(&[])), None);
    assert_eq!(
        pr_notice(
            Some("running"),
            &read(&[(
                "statusCheckRollup",
                json!([{ "status": "QUEUED", "name": "a" }])
            )])
        ),
        None
    );
}

#[test]
fn looks_only_at_branches_that_are_not_the_default() {
    assert!(worth_looking(Some("feature/x")));
    assert!(!worth_looking(Some("main")));
    assert!(!worth_looking(None));
}
