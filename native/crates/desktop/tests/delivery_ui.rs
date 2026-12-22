use dawsha_desktop::delivery_load::load_delivery;
use dawsha_desktop::delivery_ui::{
    armed_is_due, armed_still_open, can_merge, item_rows, merge_ask, notice_text, pipeline_text,
    pr_rows, provider_text, reviewers_text, source_line, vote_text, Armed, DeliveryItem,
    DeliveryPr, PrRow, LOADING_TEXT, MERGE_TITLE,
};
use dawsha_desktop::worktrees_ui::{
    folder_name, removal_copy, result_summary, risks_copy, CleanupAsk, CleanupState,
};
use dawsha_devops::model::{
    PipelineStatus, ProviderKind, PullRequest, Reviewer, ReviewerVote, WorkItem,
};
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

fn row(provider: Option<ProviderKind>, head: &str) -> PrRow {
    let mut value = pr_rows(&[delivery(provider, PipelineStatus::Passed)])
        .into_iter()
        .next()
        .expect("one row");
    value.head_sha = head.to_string();
    value
}

#[test]
fn pipeline_and_vote_words_match_the_electron_labels() {
    assert_eq!(pipeline_text(PipelineStatus::Failed), "Failed");
    assert_eq!(pipeline_text(PipelineStatus::Passed), "Passed");
    assert_eq!(pipeline_text(PipelineStatus::Running), "Running");
    assert_eq!(pipeline_text(PipelineStatus::Unknown), "No status");
    assert_eq!(vote_text(ReviewerVote::RequestChanges), "Changes requested");
    assert_eq!(
        vote_text(ReviewerVote::WaitingForAuthor),
        "Waiting for author"
    );
    assert_eq!(provider_text(ProviderKind::Azure), "Azure DevOps");
}

#[test]
fn source_line_names_the_provider_when_known() {
    assert_eq!(
        source_line(7, "dawsha", Some(ProviderKind::Github)),
        "#7 / dawsha / GitHub"
    );
    assert_eq!(source_line(7, "dawsha", None), "#7 / dawsha");
}

#[test]
fn reviewers_show_lowercase_votes_or_a_dash() {
    assert_eq!(
        reviewers_text(&pr(1, PipelineStatus::Passed)),
        "Sara (approved), Omar (waiting for author)"
    );
    let mut alone = pr(1, PipelineStatus::Passed);
    alone.reviewers.clear();
    assert_eq!(reviewers_text(&alone), "—");
}

#[test]
fn pr_rows_keep_the_read_order_and_the_fields_the_table_shows() {
    let rows = pr_rows(&[
        delivery(Some(ProviderKind::Github), PipelineStatus::Failed),
        delivery(Some(ProviderKind::Azure), PipelineStatus::Running),
    ]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].source, "#42 / dawsha / GitHub");
    assert_eq!(rows[0].target, "main");
    assert_eq!(rows[0].pipeline, PipelineStatus::Failed);
    assert_eq!(rows[0].new_comments, 3);
    assert_eq!(rows[1].source, "#42 / dawsha / Azure DevOps");
    assert_eq!(rows[1].pipeline, PipelineStatus::Running);
}

#[test]
fn work_items_list_their_state_and_project() {
    let item = WorkItem {
        id: 9,
        title: "Trial sign-up".into(),
        state: "Active".into(),
        ..WorkItem::default()
    };
    let rows = item_rows(&[DeliveryItem {
        project: "platforms".into(),
        folder: "C:\\work\\platforms".into(),
        provider: Some(ProviderKind::Azure),
        item,
    }]);
    assert_eq!(rows[0].source, "#9 / platforms / Azure DevOps");
    assert_eq!(rows[0].state, "Active");
    assert_eq!(rows[0].title, "Trial sign-up");
}

#[test]
fn merge_is_offered_only_for_github_with_a_commit() {
    assert!(can_merge(&row(Some(ProviderKind::Github), HEAD)));
    assert!(!can_merge(&row(Some(ProviderKind::Azure), HEAD)));
    assert!(!can_merge(&row(None, HEAD)));
    assert!(!can_merge(&row(Some(ProviderKind::Github), "")));
    assert!(merge_ask(&row(Some(ProviderKind::Azure), HEAD)).is_none());
}

#[test]
fn merge_ask_names_the_pull_request_on_the_message_and_the_button() {
    let ask = merge_ask(&row(Some(ProviderKind::Github), HEAD)).expect("github row asks");
    assert_eq!(ask.title, MERGE_TITLE);
    assert_eq!(ask.number, 42);
    assert_eq!(ask.folder, "C:\\Work\\dawsha");
    assert_eq!(ask.head_sha, HEAD);
    assert!(ask.body.contains("gh pr merge 42 --squash"));
    assert!(ask.body.contains("PR #42 in dawsha"));
    assert!(ask.body.contains("never force-pushes"));
    assert_eq!(ask.confirm_label, "Merge PR #42 when green");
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
fn notice_shows_loading_then_the_error_only_when_there_are_no_rows() {
    assert_eq!(
        notice_text(true, false, None).as_deref(),
        Some(LOADING_TEXT)
    );
    assert_eq!(notice_text(true, true, None), None);
    assert_eq!(
        notice_text(false, true, Some("dawsha: The token expired.")).as_deref(),
        Some("dawsha: The token expired.")
    );
    assert_eq!(notice_text(false, false, Some("")), None);
}

#[test]
fn no_data_folder_is_reported_without_reading_anything() {
    let load = load_delivery(None, &[]);
    assert!(load.prs.is_empty());
    assert!(load.items.is_empty());
    assert_eq!(
        load.error.as_deref(),
        Some("Could not find the Dawsha data folder.")
    );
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
fn filter_counts_and_rows_follow_the_filter() {
    let mut state = sample_state();
    let counts: Vec<usize> = state.filter_counts().iter().map(|entry| entry.2).collect();
    assert_eq!(counts, vec![4, 2, 1]);
    state.filter = WorktreeFilter::Risky;
    let rows = state.rows(0);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].folder, "dawsha-wt-c");
    assert!(rows[0].risky);
    assert!(!rows[0].ticked);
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
fn a_failed_fetch_is_shown_as_the_status() {
    let mut state = sample_state();
    let failed = CleanupList {
        candidates: state.candidates.clone(),
        fetch_error: Some("Network is down.".into()),
    };
    state.refreshed(&failed);
    assert_eq!(state.status, "Could not fetch: Network is down.");
}

#[test]
fn removal_confirm_names_the_folders_and_the_button_count() {
    let state = sample_state();
    let plan = state.plan();
    let copy = removal_copy(&plan);
    assert_eq!(copy.title, "Remove 2 worktrees?");
    assert_eq!(copy.button, "Remove 2 worktrees");
    assert_eq!(copy.folders, vec![SAFE_A.to_string(), SAFE_B.to_string()]);
    assert!(risks_copy(&plan).is_none());
    assert_eq!(state.remove_button(), "Remove 2 worktrees");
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
fn the_result_line_counts_removed_branches_and_kept_rows() {
    assert_eq!(result_summary(2, 0, &[]), "Removed 2 worktrees.");
    assert_eq!(
        result_summary(1, 1, &[]),
        "Removed 1 worktree and 1 branch."
    );
    assert_eq!(
        result_summary(1, 0, &["Git refused.".into()]),
        "Removed 1 worktree. 1 worktree was kept: Git refused."
    );
}

#[test]
fn folder_names_come_from_windows_and_posix_paths() {
    assert_eq!(folder_name("C:\\Work\\dawsha-wt-a\\"), "dawsha-wt-a");
    assert_eq!(folder_name("/home/dev/dawsha-wt-b"), "dawsha-wt-b");
    assert_eq!(folder_name("C:\\"), "C:");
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
