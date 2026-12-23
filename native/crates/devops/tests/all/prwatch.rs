//! Port of the Electron prWatch tests: gh watch parsing, phases, lines, logs, merge and tidy rules, notices.

use crate::support::SHA;
use dawsha_devops::pr::parse_merge_command;
use dawsha_devops::watch::{
    parse_watched_pr, should_auto_fix, should_merge, should_tidy, tidy_is_strict, WatchState,
};
use dawsha_devops::watch_text::tidy_note;
use serde_json::{json, Value};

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
