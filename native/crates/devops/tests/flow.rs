//! Pull request flow through fake gh and git: overview states, create refusals and the merge guard.

mod support;

use dawsha_devops::cli::Tools;
use dawsha_devops::flow::{run_pr_flow, ActionResult, FlowReply, Overview, PrRequest};
use dawsha_devops::prflow::{MergeMethod, PrUnavailable};
use support::{bad, ok, FakeCli, SHA};

fn git_reply(program: &str, args: &[String]) -> Option<dawsha_devops::transport::CliReply> {
    if program != "git" {
        return None;
    }
    Some(match args.first().map(String::as_str) {
        Some("rev-parse") if args.contains(&"--show-toplevel".to_owned()) => ok("/r\n"),
        Some("rev-parse") => ok("feature/x\n"),
        Some("remote") => ok("origin\n"),
        _ => ok(""),
    })
}

#[test]
fn overview_reports_no_pull_request_for_a_branch_without_one() {
    let cli = FakeCli::new(|program, args| {
        git_reply(program, args).unwrap_or_else(|| {
            if args[0] == "auth" {
                ok("")
            } else {
                bad("no pull requests found for branch \"feature/x\"")
            }
        })
    });
    let reply = run_pr_flow(
        &Tools::new(&cli, None),
        &PrRequest::Overview {
            folder: "/r".into(),
        },
    );
    assert_eq!(
        reply,
        FlowReply::Overview(Box::new(Overview::Ready {
            branch: "feature/x".into(),
            remote: "origin".into(),
            pr: None,
            checks: vec![],
            comments: vec![]
        }))
    );
}

#[test]
fn overview_reports_a_folder_that_is_not_a_repository() {
    let cli = FakeCli::new(|_, _| bad("fatal: not a git repository"));
    let reply = run_pr_flow(
        &Tools::new(&cli, None),
        &PrRequest::Overview {
            folder: "/x".into(),
        },
    );
    assert_eq!(
        reply,
        FlowReply::Overview(Box::new(Overview::Unavailable {
            reason: PrUnavailable::NotRepo,
            message: "This folder is not a git repository.".into()
        }))
    );
}

#[test]
fn create_refuses_a_bad_base_before_running_anything() {
    let cli = FakeCli::new(|_, _| ok(""));
    let reply = run_pr_flow(
        &Tools::new(&cli, None),
        &PrRequest::Create {
            folder: "/r".into(),
            title: "T".into(),
            body: String::new(),
            base: "--web".into(),
            draft: false,
        },
    );
    assert!(matches!(
        reply,
        FlowReply::Action(ActionResult::Refused { .. })
    ));
    assert!(cli.calls.borrow().is_empty());
}

#[test]
fn merge_refuses_when_the_branch_moved_since_the_tab_was_read() {
    let cli = FakeCli::new(|program, args| {
        git_reply(program, args).unwrap_or_else(|| {
            if args[0] == "auth" {
                ok("")
            } else {
                ok(&format!(
                    r#"{{"number":3,"title":"T","state":"OPEN","headRefOid":"{}"}}"#,
                    "b".repeat(40)
                ))
            }
        })
    });
    let reply = run_pr_flow(
        &Tools::new(&cli, None),
        &PrRequest::Merge {
            folder: "/r".into(),
            number: 3,
            head_sha: SHA.into(),
            method: MergeMethod::Squash,
        },
    );
    assert_eq!(
        reply,
        FlowReply::Action(ActionResult::Refused {
            error: "The branch changed since you opened this tab. Reload it and confirm again."
                .into()
        })
    );
    assert!(cli
        .calls
        .borrow()
        .iter()
        .all(|(_, args)| args.get(1).map(String::as_str) != Some("merge")));
}
