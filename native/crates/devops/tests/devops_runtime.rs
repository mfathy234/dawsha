//! Review actions: input checks, the GitHub request-changes guard, thread and pipeline checks before any write.

mod support;

use dawsha_devops::cli::Tools;
use dawsha_devops::github::GithubProvider;
use dawsha_devops::model::{LineAnchor, LineComment, ReviewVote, Side, REQUEST_CHANGES_TEXT};
use dawsha_devops::remote::GithubRemote;
use dawsha_devops::runtime::{apply_action, validate_action, DevopsAction};
use dawsha_devops::transport::CliReply;
use serde_json::json;
use support::{arg_contains, ok, ScriptedCli};

fn comment() -> LineComment {
    LineComment {
        anchor: LineAnchor {
            path: "src/app.ts".into(),
            line: 4,
            side: Side::Right,
        },
        text: "Why?".into(),
    }
}

#[test]
fn validates_text_sizes_head_shas_and_comment_anchors() {
    assert!(!validate_action(&DevopsAction::Reply {
        thread_id: "7".into(),
        text: "   ".into()
    }));
    assert!(!validate_action(&DevopsAction::Resolve {
        thread_id: String::new()
    }));
    assert!(!validate_action(&DevopsAction::Rerun {
        pipeline_id: "bad\0id".into()
    }));
    assert!(!validate_action(&DevopsAction::Review {
        vote: ReviewVote::Comment,
        text: String::new(),
        comments: vec![],
        head_sha: None
    }));
    assert!(!validate_action(&DevopsAction::Review {
        vote: ReviewVote::Approve,
        text: String::new(),
        comments: vec![],
        head_sha: Some("xyz".into())
    }));
    assert!(validate_action(&DevopsAction::Review {
        vote: ReviewVote::Approve,
        text: String::new(),
        comments: vec![],
        head_sha: Some("a".repeat(40))
    }));
    let mut bad = comment();
    bad.anchor.line = 0;
    assert!(!validate_action(&DevopsAction::Review {
        vote: ReviewVote::Comment,
        text: "x".into(),
        comments: vec![bad],
        head_sha: None
    }));
    assert!(validate_action(&DevopsAction::Review {
        vote: ReviewVote::Comment,
        text: String::new(),
        comments: vec![comment()],
        head_sha: None
    }));
}

#[test]
fn github_refuses_request_changes_without_text_before_calling_gh() {
    let cli = ScriptedCli::new(|_| ok("{}"));
    let github = GithubProvider::new(
        GithubRemote {
            host: "github.com".into(),
            owner: "team".into(),
            repo: "app".into(),
        },
        ".",
        Tools::new(&cli, None),
        None,
    );
    let action = DevopsAction::Review {
        vote: ReviewVote::RequestChanges,
        text: "  ".into(),
        comments: vec![],
        head_sha: None,
    };
    let error = apply_action(&github, 42, &action);
    assert_eq!(
        error.err().map(|e| e.message),
        Some(REQUEST_CHANGES_TEXT.to_owned())
    );
    assert_eq!(cli.programs_run(), 0);
}

#[test]
fn a_github_summary_thread_cannot_be_replied_to() {
    let cli = ScriptedCli::new(|_| ok("{}"));
    let github = GithubProvider::new(
        GithubRemote {
            host: "github.com".into(),
            owner: "team".into(),
            repo: "app".into(),
        },
        ".",
        Tools::new(&cli, None),
        None,
    );
    let action = DevopsAction::Reply {
        thread_id: "issue-3".into(),
        text: "Thanks".into(),
    };
    let error = apply_action(&github, 42, &action);
    assert_eq!(
        error.err().map(|e| e.message),
        Some("This thread is no longer available for review actions.".to_owned())
    );
    assert!(cli
        .calls
        .borrow()
        .iter()
        .all(|call| !arg_contains(&call.args, "graphql")));
}

#[test]
fn a_github_rerun_needs_a_listed_rerunnable_pipeline() {
    let cli = ScriptedCli::new(|call| {
        let args = call.args;
        let route = args.get(5).map_or("", String::as_str);
        let body = if route.ends_with("/pulls/42") {
            json!({ "head": { "sha": "a".repeat(40) } })
        } else if route.contains("/actions/runs?") {
            json!({ "workflow_runs": [{ "id": 27, "name": "Checks", "status": "completed", "conclusion": "failure" }] })
        } else {
            json!({ "check_runs": [] })
        };
        ok(&body.to_string())
    });
    let github = GithubProvider::new(
        GithubRemote {
            host: "github.com".into(),
            owner: "team".into(),
            repo: "app".into(),
        },
        ".",
        Tools::new(&cli, None),
        None,
    );
    let missing = apply_action(
        &github,
        42,
        &DevopsAction::Rerun {
            pipeline_id: "99".into(),
        },
    );
    assert_eq!(
        missing.err().map(|e| e.message),
        Some("This pipeline run is no longer available.".to_owned())
    );
    assert!(cli
        .calls
        .borrow()
        .iter()
        .all(|call| !arg_contains(&call.args, "rerun")));

    assert!(apply_action(
        &github,
        42,
        &DevopsAction::Rerun {
            pipeline_id: "27".into()
        }
    )
    .is_ok());
    assert!(cli
        .calls
        .borrow()
        .iter()
        .any(|call| arg_contains(&call.args, "actions/runs/27/rerun")));
    let _ = CliReply::default();
}
