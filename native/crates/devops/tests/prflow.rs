//! Port of the Electron prFlow tests: gh parsing, failure classes, request checks and prompt text.

mod support;

use dawsha_devops::pr::{base_problem, title_problem};
use dawsha_devops::prflow::{
    check_line, classify_gh_failure, failed_checks, feedback_message, merge_copy, parse_checks,
    parse_pr_info, parse_review_comments, parse_review_summaries, request_problem_create,
    request_problem_merge, GhProblem, MergeMethod, PrCheck, PrComment,
};
use support::SHA;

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
fn parse_checks_keeps_name_workflow_bucket_and_link() {
    let raw = serde_json::json!([
        { "name": "build", "workflow": "CI", "bucket": "fail", "link": "https://x/1" },
        { "name": "lint", "bucket": "weird" },
        { "workflow": "no name" }
    ])
    .to_string();
    let checks = parse_checks(&raw);
    assert_eq!(
        checks,
        vec![
            PrCheck {
                name: "build".into(),
                workflow: "CI".into(),
                bucket: "fail".into(),
                link: "https://x/1".into()
            },
            PrCheck {
                name: "lint".into(),
                workflow: String::new(),
                bucket: "pending".into(),
                link: String::new()
            },
        ]
    );
    let names: Vec<String> = failed_checks(&checks).into_iter().map(|c| c.name).collect();
    assert_eq!(names, vec!["build".to_string()]);
    assert!(parse_checks("garbage").is_empty());
}

#[test]
fn parse_review_comments_marks_lost_lines_as_outdated() {
    let raw = serde_json::json!([
        { "id": 1, "user": { "login": "ann" }, "body": "rename this", "path": "src/a.ts", "line": 14, "html_url": "https://x/c1" },
        { "id": 2, "user": { "login": "bob" }, "body": "old", "path": "src/b.ts", "line": null, "original_line": 7, "html_url": "" },
        { "id": 3, "user": { "login": "cy" }, "body": "", "path": "x", "line": 1 }
    ])
    .to_string();
    let comments = parse_review_comments(&raw);
    assert_eq!(comments.len(), 2);
    assert_eq!(comments[0].author, "ann");
    assert_eq!(comments[0].path.as_deref(), Some("src/a.ts"));
    assert_eq!((comments[0].line, comments[0].outdated), (Some(14), false));
    assert_eq!((comments[1].line, comments[1].outdated), (Some(7), true));
    assert!(parse_review_comments("{}").is_empty());
}

#[test]
fn parse_review_summaries_keeps_reviews_with_a_body() {
    let raw = serde_json::json!({ "reviews": [
        { "author": { "login": "dee" }, "state": "CHANGES_REQUESTED", "body": "needs tests" },
        { "author": { "login": "eve" }, "body": "" }
    ] })
    .to_string();
    let summaries = parse_review_summaries(&raw);
    assert_eq!(summaries.len(), 1);
    assert_eq!(
        (summaries[0].author.as_str(), summaries[0].path.clone()),
        ("dee", None)
    );
}

#[test]
fn classify_gh_failure_tells_the_states_apart() {
    assert_eq!(
        classify_gh_failure(r#"no pull requests found for branch "x""#),
        Some(GhProblem::NoPr)
    );
    assert_eq!(
        classify_gh_failure(
            "You are not logged into any GitHub hosts. To log in, run: gh auth login"
        ),
        Some(GhProblem::SignedOut)
    );
    assert_eq!(
        classify_gh_failure(
            "none of the git remotes configured for this repository point to a known GitHub host"
        ),
        Some(GhProblem::NoRemote)
    );
    assert_eq!(
        classify_gh_failure("fatal: not a git repository"),
        Some(GhProblem::NotRepo)
    );
    assert_eq!(classify_gh_failure("something else broke"), None);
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

#[test]
fn merge_copy_names_the_pull_request() {
    let copy = merge_copy(9, "Add config tab", "main", MergeMethod::Squash);
    assert!(copy.body.contains("#9 Add config tab"));
    assert!(copy.body.contains("main"));
    assert_eq!(copy.confirm_label, "Merge #9 Add config tab");
}
