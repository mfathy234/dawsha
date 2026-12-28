//! Pull request flow through fake gh and git: overview states, create refusals and the merge guard.

use crate::support::{ok, FakeCli, SHA};
use dawsha_devops::cli::Tools;
use dawsha_devops::flow::{run_pr_flow, ActionResult, FlowReply, PrRequest};
use dawsha_devops::prflow::MergeMethod;

fn git_reply(program: &str, args: &[String]) -> Option<dawsha_devops::transport::CliReply> {
    if program != "git" {
        return None;
    }
    // The two options before the command keep a repository's settings from starting a program.
    let args = args.get(2..).unwrap_or_default();
    Some(match args.first().map(String::as_str) {
        Some("rev-parse") if args.contains(&"--show-toplevel".to_owned()) => ok("/r\n"),
        Some("rev-parse") => ok("feature/x\n"),
        Some("remote") => ok("origin\n"),
        _ => ok(""),
    })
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
