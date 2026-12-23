use dawsha_desktop::delivery_detail::detail_view;
use dawsha_devops::model::{
    LineAnchor, Pipeline, PipelineStatus, ProviderKind, PullRequest, PullRequestDetail,
    ReviewComment, ReviewThread, Reviewer, ReviewerVote, Side,
};

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn reviewer(name: &str, vote: ReviewerVote, is_me: bool) -> Reviewer {
    Reviewer {
        name: name.into(),
        vote,
        is_me,
    }
}

fn comment(author: &str, text: &str) -> ReviewComment {
    ReviewComment {
        id: format!("c-{author}"),
        author: author.into(),
        text: text.into(),
        date: "2026-12-20T09:00:00Z".into(),
    }
}

fn thread(id: &str, line: Option<u64>, outdated: bool, resolved: bool) -> ReviewThread {
    ReviewThread {
        id: id.into(),
        anchor: line.map(|line| LineAnchor {
            path: "src/sender.rs".into(),
            line,
            side: Side::Right,
        }),
        outdated,
        resolved,
        comments: vec![
            comment("Nour", "Please rename this"),
            comment("Ben", "Done"),
        ],
    }
}

fn detail(reviewers: Vec<Reviewer>, threads: Vec<ReviewThread>) -> PullRequestDetail {
    PullRequestDetail {
        pull: PullRequest {
            id: 12,
            title: "Fix sender".into(),
            url: "https://github.test/acme/app/pull/12".into(),
            description: "Stops the sender retrying forever.".into(),
            author: "Nour".into(),
            is_mine: true,
            branch: "fix/sender".into(),
            target: "main".into(),
            head_sha: HEAD.into(),
            pipeline: PipelineStatus::Failed,
            reviewers,
            waiting_on_me: false,
            new_comments: 3,
            last_comment_by_me: false,
            unread_since_mine: 0,
            notices: vec!["Rebase needed".into()],
            work_items: vec![],
        },
        files: vec![],
        threads,
        pipelines: vec![
            Pipeline {
                id: "1".into(),
                name: "build".into(),
                status: PipelineStatus::Failed,
                rerunnable: true,
            },
            Pipeline {
                id: "2".into(),
                name: "unit".into(),
                status: PipelineStatus::Passed,
                rerunnable: false,
            },
        ],
    }
}

#[test]
fn the_detail_view_carries_checks_threads_and_the_total_for_marking_read() {
    let pr = detail(
        vec![reviewer("Ana", ReviewerVote::Approve, false)],
        vec![
            thread("t1", Some(4), false, true),
            thread("t2", None, false, false),
        ],
    );
    let view = detail_view(&pr, Some(ProviderKind::Github));
    assert_eq!(view.url, "https://github.test/acme/app/pull/12");
    assert_eq!(view.number, 12);
    assert_eq!(view.pipeline, "The pipeline failed");
    assert_eq!(view.pipeline_status, PipelineStatus::Failed);
    assert_eq!(view.reviewers, "Ana approved");
    assert_eq!(view.description, "Stops the sender retrying forever.");
    assert_eq!(view.notices, vec!["Rebase needed".to_string()]);
    assert_eq!(view.checks.len(), 2);
    assert_eq!(view.checks[0].name, "build");
    assert_eq!(view.checks[1].status, PipelineStatus::Passed);
    assert_eq!(view.threads.len(), 2);
    assert_eq!(view.threads[0].heading, "Thread by Nour on line 4");
    assert!(view.threads[0].resolved);
    assert_eq!(view.threads[0].comments[1].author, "Ben");
    assert_eq!(view.new_comments, 3);
}
