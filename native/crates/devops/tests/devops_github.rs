//! GitHub provider through a fake gh: account status, pull request reads, review submission, threads, pipelines and links.

mod support;

use dawsha_devops::cli::Tools;
use dawsha_devops::github::GithubProvider;
use dawsha_devops::model::{AccountState, PipelineStatus, ReviewVote, Side, Via};
use dawsha_devops::provider::DevopsProvider;
use dawsha_devops::remote::GithubRemote;
use serde_json::{json, Value};
use support::{arg_contains, has_arg, ok, stdin_json, ScriptedCli};

const GITHUB: &str = include_str!("fixtures/devops/github.json");

fn fixture() -> Value {
    serde_json::from_str(GITHUB).unwrap_or(Value::Null)
}

fn remote() -> GithubRemote {
    GithubRemote {
        host: "github.com".into(),
        owner: "team".into(),
        repo: "app".into(),
    }
}

fn provider<'a>(cli: &'a ScriptedCli, token: Option<&str>) -> GithubProvider<'a> {
    GithubProvider::new(
        remote(),
        ".",
        Tools::new(cli, None),
        token.map(str::to_owned),
    )
}

/// Answers `gh api user` with sam and anything else with the value `other`.
fn answer_user(args: &[String], other: Value) -> Value {
    if has_arg(args, "user") {
        json!({ "login": "sam" })
    } else {
        other
    }
}

#[test]
fn reads_pull_requests_and_submits_reviews_through_gh_api() {
    let cli = ScriptedCli::new(|call| {
        let body = if has_arg(call.args, "graphql") {
            fixture()
        } else {
            answer_user(call.args, json!({}))
        };
        ok(&body.to_string())
    });
    let github = provider(&cli, None);
    let status = github.status();
    assert_eq!(status.state, AccountState::Connected);
    assert_eq!(status.account.as_deref(), Some("sam"));
    assert_eq!(status.via, Some(Via::Cli));

    let prs = github.list_my_pull_requests().unwrap_or_default();
    assert_eq!(prs.len(), 1);
    assert_eq!(prs[0].id, 42);
    assert_eq!(prs[0].title, "Fix retry");
    assert_eq!(prs[0].pipeline, PipelineStatus::Failed);
    assert!(prs[0].waiting_on_me);

    let refused = github.submit_review(42, ReviewVote::RequestChanges, "   ", &[], None);
    assert_eq!(
        refused.err().map(|e| e.message),
        Some("Add an overall comment or a line draft before requesting changes.".to_owned())
    );

    assert!(github
        .submit_review(42, ReviewVote::Approve, "", &[], None)
        .is_ok());
    let last = cli.calls.borrow().last().cloned();
    assert!(last.is_some_and(|call| arg_contains(&call.args, "repos/team/app/pulls/42/reviews")));
}

#[test]
fn a_gh_call_without_stored_credentials_passes_no_token_in_arguments() {
    let cli = ScriptedCli::new(|call| ok(&answer_user(call.args, json!({})).to_string()));
    let github = provider(&cli, Some("secret-token"));
    let status = github.status();
    assert_eq!(status.via, Some(Via::Token));
    assert!(status.has_token);
    let calls = cli.calls.borrow();
    assert!(calls
        .iter()
        .all(|call| !call.args.iter().any(|arg| arg.contains("secret-token"))));
    assert!(calls.iter().all(|call| call
        .env
        .iter()
        .any(|(key, value)| key == "GH_TOKEN" && value == "secret-token")));
}

#[test]
fn reads_file_hunks_review_bodies_threads_and_actions_runs() {
    let fixture = fixture();
    let expected_patch = fixture["files"][0]["patch"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let cli = ScriptedCli::new(move |call| {
        let args = call.args;
        let route = args.get(5).map_or("", String::as_str);
        let body = if has_arg(args, "user") {
            json!({ "login": "sam" })
        } else if route.contains("/files?") {
            fixture["files"].clone()
        } else if route.contains("/reviews?") {
            fixture["review"].clone()
        } else if route.contains("/issues/42/comments?") {
            json!([])
        } else if route.contains("/actions/runs?") {
            fixture["actions"].clone()
        } else if route.contains("/check-runs?") {
            json!({ "check_runs": [] })
        } else if route.ends_with("/pulls/42") {
            json!({ "head": { "sha": "a".repeat(40) } })
        } else if has_arg(args, "graphql") {
            let request: Value = call
                .stdin
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or(Value::Null);
            let text = request["query"].as_str().unwrap_or("");
            let pull = if text.contains("reviewThreads(first:50") {
                let outdated = json!({ "id": "PRRT_8", "path": "src/app.ts", "line": null, "originalLine": 7, "diffSide": "RIGHT", "isResolved": false, "comments": { "nodes": [{ "databaseId": 12, "author": { "login": "alex" }, "body": "Old", "createdAt": "2026-12-10T11:00:00Z" }] } });
                json!({ "reviewThreads": { "nodes": [fixture["thread"].clone(), outdated] } })
            } else {
                fixture["data"]["repository"]["pullRequests"]["nodes"][0].clone()
            };
            json!({ "data": { "repository": { "pullRequest": pull } } })
        } else {
            json!({})
        };
        ok(&body.to_string())
    });
    let github = provider(&cli, None);
    let pull = github.get_pull_request(42, true);
    let pull = match pull {
        Ok(pull) => pull,
        Err(error) => panic!("detail failed: {error}"),
    };
    assert_eq!(pull.files.len(), 1);
    assert_eq!(pull.files[0].path, "src/app.ts");
    assert_eq!(pull.files[0].patch, expected_patch);
    assert_eq!(pull.pipelines.len(), 1);
    assert_eq!(pull.pipelines[0].id, "27");
    assert_eq!(pull.pipelines[0].status, PipelineStatus::Failed);
    assert!(pull.pipelines[0].rerunnable);

    assert_eq!(pull.threads.len(), 3);
    assert_eq!(pull.threads[0].anchor, None);
    assert_eq!(
        pull.threads[0].comments[0].text,
        "Check the retry contract."
    );
    assert_eq!(pull.threads[1].id, "PRRT_7");
    assert_eq!(
        pull.threads[1].anchor.as_ref().map(|a| (a.line, a.side)),
        Some((4, Side::Right))
    );
    assert!(pull.threads[2].outdated);
    assert_eq!(pull.threads[2].anchor.as_ref().map(|a| a.line), Some(7));

    assert!(github
        .reply_to_thread(42, "PRRT_7", "Added coverage.", None)
        .is_ok());
    let reply = cli.calls.borrow().last().map(stdin_json);
    assert_eq!(
        reply.and_then(|v| v["variables"]["body"].as_str().map(str::to_owned)),
        Some("Added coverage.".to_owned())
    );
}

#[test]
fn links_pull_requests_to_the_issues_they_close() {
    let mut node = fixture()["data"]["repository"]["pullRequests"]["nodes"][0].clone();
    node["body"] = json!("Fixes #7 and closes #8");
    node["closingIssuesReferences"] = json!({ "nodes": [{ "number": 8 }, { "number": 9 }] });
    let cli = ScriptedCli::new(move |call| {
        let body = if has_arg(call.args, "user") {
            json!({ "login": "sam" })
        } else {
            json!({ "data": { "repository": { "pullRequests": { "nodes": [node.clone()] } } } })
        };
        ok(&body.to_string())
    });
    let prs = provider(&cli, None)
        .list_my_pull_requests()
        .unwrap_or_default();
    assert_eq!(prs[0].work_items, vec![8, 9, 7]);
}

#[test]
fn refuses_a_line_review_when_the_head_moved() {
    let cli = ScriptedCli::new(|call| {
        let body = if has_arg(call.args, "graphql") {
            json!({ "data": { "repository": { "pullRequest": { "id": "PR_1", "headRefOid": "b".repeat(40) } } } })
        } else {
            json!({})
        };
        ok(&body.to_string())
    });
    let comment = dawsha_devops::model::LineComment {
        anchor: dawsha_devops::model::LineAnchor {
            path: "src/app.ts".into(),
            line: 4,
            side: Side::Right,
        },
        text: "Why?".into(),
    };
    let error = provider(&cli, None).submit_review(
        42,
        ReviewVote::Comment,
        "",
        &[comment],
        Some(&"a".repeat(40)),
    );
    assert_eq!(
        error.err().map(|e| e.message),
        Some("The PR changed. Check the new diff before submitting line comments.".to_owned())
    );
}

#[test]
fn an_unknown_check_cannot_be_rerun_and_a_gh_failure_is_classified() {
    let cli =
        ScriptedCli::new(|_| support::bad("HTTP 403: Resource not accessible by integration"));
    let github = provider(&cli, None);
    let status = github.status();
    assert_eq!(status.state, AccountState::MissingPermission);
    let rerun = github.rerun_pipeline(42, "check-1");
    assert_eq!(
        rerun.err().map(|e| e.message),
        Some("This check cannot be rerun from Dawsha.".to_owned())
    );
    assert!(cli
        .calls
        .borrow()
        .iter()
        .all(|call| !arg_contains(&call.args, "check-1")));
}

#[test]
fn a_missing_gh_program_is_reported_as_cli_missing() {
    let cli = ScriptedCli::new(|_| dawsha_devops::transport::CliReply {
        ok: false,
        missing: true,
        stdout: String::new(),
        message: String::new(),
    });
    let status = provider(&cli, None).status();
    assert_eq!(status.state, AccountState::CliMissing);
}

#[test]
fn a_signed_out_gh_gets_the_login_command_and_a_bad_token_gets_the_invalid_flag() {
    let signed_out = ScriptedCli::new(|_| {
        support::bad("To get started with GitHub CLI, please run: gh auth login")
    });
    let status = provider(&signed_out, None).status();
    assert_eq!(status.state, AccountState::SignedOut);
    assert_eq!(
        status.command.as_deref(),
        Some("gh auth login --hostname github.com")
    );

    let bad_token = ScriptedCli::new(|_| support::bad("HTTP 401: Bad credentials"));
    let status = provider(&bad_token, Some("t")).status();
    assert!(status.invalid_token);
    assert_eq!(status.command, None);
}
