use dawsha_desktop::delivery_ui::{
    armed_is_due, armed_still_open, pr_rows, Armed, DeliveryPr, MERGE_TITLE,
};
use dawsha_devops::model::{PipelineStatus, ProviderKind, PullRequest, Reviewer, ReviewerVote};

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn pr(id: u64, pipeline: PipelineStatus) -> PullRequest {
    PullRequest {
        id,
        title: format!("Fix sender {id}"),
        url: format!("https://example.test/pull/{id}"),
        description: String::new(),
        author: "Nour".into(),
        is_mine: true,
        branch: "fix/sender".into(),
        target: "main".into(),
        head_sha: HEAD.into(),
        pipeline,
        reviewers: vec![
            Reviewer {
                name: "Sara".into(),
                vote: ReviewerVote::Approve,
                is_me: false,
            },
            Reviewer {
                name: "Omar".into(),
                vote: ReviewerVote::WaitingForAuthor,
                is_me: false,
            },
        ],
        waiting_on_me: false,
        new_comments: 3,
        last_comment_by_me: false,
        unread_since_mine: 0,
        notices: Vec::new(),
        work_items: Vec::new(),
    }
}

fn delivery(provider: Option<ProviderKind>, pipeline: PipelineStatus) -> DeliveryPr {
    DeliveryPr {
        folder: "C:\\Work\\dawsha".into(),
        project: "dawsha".into(),
        provider,
        pr: pr(42, pipeline),
    }
}

#[test]
fn armed_merge_runs_only_when_its_checks_passed_on_the_agreed_commit() {
    let armed = Armed {
        folder: "C:\\Work\\dawsha".into(),
        number: 42,
        title: "Fix sender 42".into(),
        head_sha: HEAD.into(),
    };
    let passed = pr_rows(&[delivery(Some(ProviderKind::Github), PipelineStatus::Passed)]);
    let failed = pr_rows(&[delivery(Some(ProviderKind::Github), PipelineStatus::Failed)]);
    assert!(armed_is_due(&armed, &passed));
    assert!(!armed_is_due(&armed, &failed));
    assert!(!armed_is_due(&armed, &[]));
    let mut moved = passed.clone();
    moved[0].head_sha = "fedcba9876543210fedcba9876543210fedcba98".into();
    assert!(!armed_is_due(&armed, &moved));
}

#[test]
fn an_armed_merge_is_disarmed_when_its_pull_request_leaves_the_read() {
    let open = vec![DeliveryPr {
        folder: "C:/Work/app".into(),
        project: "app".into(),
        provider: Some(ProviderKind::Github),
        pr: pr(12, PipelineStatus::Passed),
    }];
    let rows = pr_rows(&open);
    let armed = Armed {
        folder: "C:/Work/app".into(),
        number: 12,
        title: MERGE_TITLE.into(),
        head_sha: HEAD.into(),
    };
    assert!(armed_still_open(&armed, &rows));
    assert!(!armed_still_open(&armed, &[]));
    let other = Armed {
        number: 13,
        ..armed.clone()
    };
    assert!(!armed_still_open(&other, &rows));
}
