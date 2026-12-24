//! Port of the Dawsha 1 prFlow tests: gh parsing, failure classes, request checks and prompt text.

use crate::support::SHA;
use dawsha_devops::pr::{base_problem, title_problem};
use dawsha_devops::prflow::{
    check_line, feedback_message, parse_pr_info, request_problem_create, request_problem_merge,
    MergeMethod, PrCheck, PrComment,
};

#[test]
fn parse_pr_info_reads_gh_pr_view_json() {
    let raw = serde_json::json!({ "number": 12, "title": "Fix it", "url": "https://github.com/o/r/pull/12", "state": "OPEN", "isDraft": true, "baseRefName": "main", "headRefName": "fix", "headRefOid": SHA, "mergeable": "CONFLICTING", "reviewDecision": "CHANGES_REQUESTED" }).to_string();
    let pr = parse_pr_info(&raw).expect("pull request");
    assert_eq!(
        (pr.number, pr.state.as_str(), pr.is_draft),
        (12, "OPEN", true)
    );
    assert_eq!(
        (pr.base.as_str(), pr.head.as_str(), pr.head_sha.as_str()),
        ("main", "fix", SHA)
    );
    assert_eq!(pr.mergeable, "CONFLICTING");
    assert_eq!(parse_pr_info("not json"), None);
    assert_eq!(parse_pr_info(r#"{"number":"3"}"#), None);
    assert_eq!(parse_pr_info("[]"), None);
}

#[test]
fn title_and_base_checks_refuse_bad_input() {
    assert_eq!(title_problem("Fix the thing"), None);
    assert!(title_problem("").is_some());
    assert!(title_problem("two\nlines").is_some());
    assert!(title_problem(&"x".repeat(300)).is_some());
    assert_eq!(base_problem(""), None);
    assert_eq!(base_problem("main"), None);
    assert_eq!(base_problem("release/1.8"), None);
    for bad in ["--web", "-x", "a..b", "a b", "x;y", "a/", "a.lock", "$(x)"] {
        assert!(base_problem(bad).is_some(), "{bad}");
    }
}

#[test]
fn create_and_merge_requests_are_checked_as_a_whole() {
    assert_eq!(request_problem_create("T", "", "main"), None);
    assert!(request_problem_create("T", "", "--x").is_some());
    assert_eq!(request_problem_merge(3, SHA), None);
    assert!(request_problem_merge(0, SHA).is_some());
    assert!(request_problem_merge(3, "abc").is_some());
    assert_eq!(MergeMethod::parse("squash"), Some(MergeMethod::Squash));
    assert_eq!(MergeMethod::parse("force"), None);
}

#[test]
fn agent_prompt_carries_comments_and_failing_checks() {
    let comments = vec![
        PrComment {
            id: 1,
            author: "ann".into(),
            body: "rename\nthis".into(),
            path: Some("src/a.ts".into()),
            line: Some(4),
            url: String::new(),
            outdated: false,
        },
        PrComment {
            id: -1,
            author: "dee".into(),
            body: "needs tests".into(),
            path: None,
            line: None,
            url: String::new(),
            outdated: false,
        },
    ];
    let failures = vec![PrCheck {
        name: "build".into(),
        workflow: "CI".into(),
        bucket: "fail".into(),
        link: "https://x/1".into(),
    }];
    let text = feedback_message(9, "Add config tab", &comments, &failures);
    assert!(text.contains("#9 (Add config tab)"));
    assert!(text.contains("- @src/a.ts#L4 ann: rename this"));
    assert!(text.contains("- dee: needs tests"));
    assert!(text.contains("- CI / build (https://x/1)"));
    assert_eq!(check_line(&failures[0]), "CI / build (https://x/1)");
}
