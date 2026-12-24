use dawsha_desktop::delivery_ui::{
    armed_is_due, armed_still_open, pr_rows, Armed, DeliveryPr, MERGE_TITLE,
};
use dawsha_desktop::worktrees_ui::{risks_copy, CleanupAsk, CleanupState};
use dawsha_devops::model::{PipelineStatus, ProviderKind, PullRequest, Reviewer, ReviewerVote};
use dawsha_workspace::{CleanupCandidate, CleanupList, WorktreeFilter};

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

fn candidate(path: &str, branch: &str) -> CleanupCandidate {
    CleanupCandidate {
        path: path.into(),
        branch: branch.into(),
        merged: true,
        size_bytes: 1024,
        size_capped: false,
        created_at: 0,
        dirty_files: 0,
        ignored_files: 0,
        ignored_names: Vec::new(),
        status_known: true,
        locked: false,
        missing: false,
        ahead: 0,
        has_upstream: true,
        in_use: false,
    }
}

fn risky(path: &str) -> CleanupCandidate {
    CleanupCandidate {
        dirty_files: 2,
        ..candidate(path, "feat/unsaved")
    }
}

fn listing(candidates: Vec<CleanupCandidate>) -> CleanupList {
    CleanupList {
        candidates,
        fetch_error: None,
    }
}

const SAFE_A: &str = "C:\\Work\\dawsha-wt-a";
const SAFE_B: &str = "C:\\Work\\dawsha-wt-b";
const RISKY_C: &str = "C:\\Work\\dawsha-wt-c";
const IN_USE_D: &str = "C:\\Work\\dawsha-wt-d";

fn sample_state() -> CleanupState {
    let in_use = CleanupCandidate {
        in_use: true,
        ..candidate(IN_USE_D, "feat/open")
    };
    let list = listing(vec![
        candidate(SAFE_A, "feat/a"),
        candidate(SAFE_B, "feat/b"),
        risky(RISKY_C),
        in_use,
    ]);
    CleanupState::new("dawsha", "C:\\Work\\dawsha", &list)
}

#[test]
fn safe_rows_start_ticked_and_risky_or_in_use_rows_never_do() {
    let state = sample_state();
    assert_eq!(state.ticks, vec![SAFE_A.to_string(), SAFE_B.to_string()]);
    let plan = state.plan();
    assert_eq!(plan.items.len(), 2);
    assert!(plan.risky.is_empty());
}

#[test]
fn where_work_is_kept_a_worktree_with_unsaved_or_unpushed_work_is_never_planned() {
    let mut state = sample_state();
    state.keep_risky = true;
    state.toggle(RISKY_C, true);
    state.toggle_shown(true);
    let plan = state.plan();
    assert!(plan.risky.is_empty());
    assert!(plan.items.iter().all(|item| item.path != RISKY_C));
}

#[test]
fn a_row_in_use_cannot_be_ticked() {
    let mut state = sample_state();
    state.toggle(IN_USE_D, true);
    assert!(!state.ticks.contains(&IN_USE_D.to_string()));
    state.toggle(RISKY_C, true);
    assert!(state.ticks.contains(&RISKY_C.to_string()));
    let plan = state.plan();
    assert_eq!(plan.risky.len(), 1);
    assert!(plan
        .items
        .iter()
        .any(|item| item.path == RISKY_C && item.force));
}

#[test]
fn select_all_only_ticks_removable_rows_the_filter_shows() {
    let mut state = sample_state();
    state.toggle_shown(false);
    assert!(state.ticks.is_empty());
    state.filter = WorktreeFilter::Risky;
    state.toggle_shown(true);
    assert_eq!(state.ticks, vec![RISKY_C.to_string()]);
    state.filter = WorktreeFilter::All;
    assert!(!state.all_shown_ticked());
}

#[test]
fn refresh_keeps_ticks_on_rows_still_removable_and_ticks_new_safe_rows() {
    let mut state = sample_state();
    state.toggle(RISKY_C, true);
    let refreshed = listing(vec![
        candidate(SAFE_A, "feat/a"),
        CleanupCandidate {
            in_use: true,
            ..candidate(SAFE_B, "feat/b")
        },
        risky(RISKY_C),
        candidate("C:\\Work\\dawsha-wt-e", "feat/e"),
    ]);
    state.refreshed(&refreshed);
    assert!(state.ticks.contains(&SAFE_A.to_string()));
    assert!(!state.ticks.contains(&SAFE_B.to_string()));
    assert!(state.ticks.contains(&RISKY_C.to_string()));
    assert!(state.ticks.contains(&"C:\\Work\\dawsha-wt-e".to_string()));
    assert_eq!(state.status, "Up to date with the remote.");
}

#[test]
fn risky_removal_asks_once_more_naming_the_branch_and_reason() {
    let mut state = sample_state();
    state.toggle(RISKY_C, true);
    let plan = state.plan();
    let copy = risks_copy(&plan).expect("risky plan asks");
    assert_eq!(copy.title, "Remove worktrees that may lose work?");
    assert!(copy.body.contains("feat/unsaved"));
    assert!(copy.body.contains("uncommitted"));
    assert!(copy.button.starts_with("Remove "));
    let ask = CleanupAsk::Removal(plan);
    assert!(matches!(ask, CleanupAsk::Removal(_)));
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
