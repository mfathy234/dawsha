use dawsha_desktop::accounts_view::{AccountRow, AccountsView, LimitBar};
use dawsha_desktop::home_limits::{lead_bar, limit_cards, whole_percent};
use dawsha_desktop::home_needs::{
    needs_items, prompt_line, quick_replies, NeedsRow, QuickReply, WAITING_TEXT,
};
use dawsha_desktop::home_peek::preview_lines;
use dawsha_desktop::home_pr::{
    number_text, pick_pull_request, pipeline_rank, pr_steps, subtitle, PrListed, StepState,
};
use dawsha_desktop::home_pr_load::load_pull_requests;
use dawsha_desktop::home_upnext::{count_text, up_next, when_text};
use dawsha_desktop::pane::Kind;
use dawsha_devops::model::{PipelineStatus, PullRequest, Reviewer, ReviewerVote};
use std::path::PathBuf;

const HOUR: i64 = 3_600_000;
const MINUTE: i64 = 60_000;
const NOW: i64 = 1_780_000_000_000;

const CLAUDE_EDIT: &str = " Edit file
 src/sender.ts
 ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
  12   const wait = backoff(attempt)
 Do you want to make this edit to sender.ts?
 ❯ 1. Yes
   2. Yes, and don't ask again this session (shift+tab)
   3. No, and tell Claude what to do differently (esc)";

const MODEL_MENU: &str =
    " Select model\n ❯ 1. Default\n   2. Sonnet\n   3. Haiku\n Enter to confirm · Esc to exit";

fn limit(label: &str, percent: f64, resets_at: Option<i64>) -> LimitBar {
    LimitBar {
        label: label.to_string(),
        percent,
        reset: String::new(),
        resets_at,
    }
}

fn account(name: &str, active: bool, needs_login: bool, limits: Vec<LimitBar>) -> AccountRow {
    AccountRow {
        id: format!("id-{name}"),
        name: name.to_string(),
        label: name.to_string(),
        email: format!("{name}@example.test"),
        plan: None,
        organization: None,
        age: None,
        color: "blue".to_string(),
        active,
        enabled: true,
        needs_login,
        limits,
    }
}

fn view(rows: Vec<AccountRow>) -> AccountsView {
    AccountsView {
        available: true,
        rows,
        ..AccountsView::default()
    }
}

#[test]
fn whole_percent_keeps_the_share_between_zero_and_one_hundred() {
    assert_eq!(whole_percent(-5.0), 0);
    assert_eq!(whole_percent(150.0), 100);
    assert_eq!(whole_percent(33.4), 33);
    assert_eq!(whole_percent(66.5), 67);
    assert_eq!(whole_percent(f64::NAN), 0);
    assert_eq!(whole_percent(f64::INFINITY), 0);
}

#[test]
fn the_lead_window_is_the_open_one_closest_to_its_cap() {
    let bars = vec![
        limit("5-hour", 40.0, Some(NOW + HOUR)),
        limit("Weekly", 90.0, Some(NOW - MINUTE)),
    ];
    assert_eq!(
        lead_bar(&bars, NOW).map(|bar| bar.label.as_str()),
        Some("5-hour")
    );
}

#[test]
fn when_every_window_has_reset_the_highest_one_leads() {
    let bars = vec![
        limit("5-hour", 40.0, Some(NOW - MINUTE)),
        limit("Weekly", 90.0, Some(NOW - MINUTE)),
    ];
    assert_eq!(
        lead_bar(&bars, NOW).map(|bar| bar.label.as_str()),
        Some("Weekly")
    );
    assert!(lead_bar(&[], NOW).is_none());
}

#[test]
fn a_window_without_a_reset_time_counts_as_open() {
    let bars = vec![
        limit("5-hour", 10.0, None),
        limit("Weekly", 70.0, Some(NOW - 1)),
    ];
    assert_eq!(lead_bar(&bars, NOW).map(|bar| bar.percent), Some(10.0));
}

#[test]
fn a_card_per_account_leads_with_its_window_and_hides_no_login_detail() {
    let rows = vec![
        account(
            "Work",
            true,
            false,
            vec![
                limit("5-hour", 62.4, Some(NOW + HOUR)),
                limit("Weekly", 18.0, None),
            ],
        ),
        account("Spare", false, true, Vec::new()),
    ];
    let cards = limit_cards(&view(rows), NOW);
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0].name, "Work");
    assert!(cards[0].active);
    assert_eq!(cards[0].lead.as_ref().map(|lead| lead.percent), Some(62));
    assert!(cards[1].needs_login);
    assert!(cards[1].lead.is_none());
}

#[test]
fn up_next_lists_only_resets_still_ahead_soonest_first() {
    let rows = vec![account(
        "Work",
        true,
        false,
        vec![
            limit("Weekly", 30.0, Some(NOW + 5 * HOUR)),
            limit("5-hour", 20.0, Some(NOW + HOUR)),
            limit("Old", 10.0, Some(NOW - HOUR)),
            limit("Unknown", 10.0, None),
        ],
    )];
    let slots = up_next(Some(&view(rows)), NOW);
    let subs: Vec<&str> = slots.iter().map(|slot| slot.sub.as_str()).collect();
    assert_eq!(subs, vec!["5-hour limit · Work", "Weekly limit · Work"]);
    assert!(slots.iter().all(|slot| slot.title == "Claude Code resets"));
}

#[test]
fn up_next_is_empty_without_accounts_and_counts_read_as_worded() {
    assert!(up_next(None, NOW).is_empty());
    assert_eq!(count_text(0), "Nothing queued");
    assert_eq!(count_text(2), "2 ahead");
}

#[test]
fn a_time_today_reads_as_clock_and_later_days_as_a_weekday() {
    let today = when_text(NOW, NOW);
    assert_eq!(today.len(), 5);
    assert!(today.contains(':'));
    let later = when_text(NOW + 3 * 24 * HOUR, NOW);
    assert_eq!(later.len(), 3);
}

const ALL_PASS: PipelineStatus = PipelineStatus::Passed;

fn pr(id: u64, pipeline: PipelineStatus, votes: &[ReviewerVote]) -> PullRequest {
    PullRequest {
        id,
        title: format!("Change {id}"),
        url: String::new(),
        description: String::new(),
        author: "me".to_string(),
        is_mine: true,
        branch: "feat/x".to_string(),
        target: "main".to_string(),
        head_sha: String::new(),
        pipeline,
        reviewers: votes
            .iter()
            .enumerate()
            .map(|(index, vote)| Reviewer {
                name: format!("reviewer {index}"),
                vote: *vote,
                is_me: false,
            })
            .collect(),
        waiting_on_me: false,
        new_comments: 0,
        last_comment_by_me: false,
        unread_since_mine: 0,
        notices: Vec::new(),
        work_items: Vec::new(),
    }
}

fn listed(project: &str, pr: PullRequest) -> PrListed {
    PrListed {
        project: project.to_string(),
        pr,
    }
}

#[test]
fn a_passing_pull_request_leads_then_a_failing_one() {
    assert!(pipeline_rank(ALL_PASS) < pipeline_rank(PipelineStatus::Failed));
    assert!(pipeline_rank(PipelineStatus::Failed) < pipeline_rank(PipelineStatus::Running));
    let items = vec![
        listed("Sample", pr(1, PipelineStatus::Failed, &[])),
        listed("Sample", pr(2, ALL_PASS, &[])),
        listed("Sample", pr(3, ALL_PASS, &[])),
    ];
    assert_eq!(pick_pull_request(&items).map(|item| item.pr.id), Some(2));
    assert!(pick_pull_request(&[]).is_none());
}

#[test]
fn a_failed_check_stops_the_review_and_merge_steps() {
    let steps = pr_steps(&pr(1, PipelineStatus::Failed, &[ReviewerVote::Approve]));
    assert_eq!(steps.checks, StepState::Fail);
    assert_eq!(steps.review, StepState::Todo);
    assert_eq!(steps.merge, StepState::Todo);
}

#[test]
fn a_passing_pull_request_waits_for_review_unless_approved() {
    let unreviewed = pr_steps(&pr(1, ALL_PASS, &[]));
    assert_eq!(unreviewed.checks, StepState::Ok);
    assert_eq!(unreviewed.review, StepState::Active);
    assert_eq!(unreviewed.merge, StepState::Active);

    let approved = pr_steps(&pr(2, ALL_PASS, &[ReviewerVote::Approve]));
    assert_eq!(approved.review, StepState::Ok);
    assert_eq!(approved.merge, StepState::Active);

    let changes = pr_steps(&pr(3, ALL_PASS, &[ReviewerVote::RequestChanges]));
    assert_eq!(changes.review, StepState::Active);
    assert_eq!(changes.merge, StepState::Todo);
}

#[test]
fn a_running_or_unreported_pipeline_reads_as_its_checks_row() {
    assert_eq!(
        pr_steps(&pr(1, PipelineStatus::Running, &[])).checks,
        StepState::Active
    );
    assert_eq!(
        pr_steps(&pr(1, PipelineStatus::Unknown, &[])).checks,
        StepState::Todo
    );
}

#[test]
fn the_card_words_the_project_checks_and_number() {
    let item = listed("Sample", pr(42, ALL_PASS, &[]));
    assert_eq!(subtitle(&item), "Sample · Checks passed");
    assert_eq!(number_text(&item.pr), "#42");
    let unknown = listed("Sample", pr(7, PipelineStatus::Unknown, &[]));
    assert_eq!(subtitle(&unknown), "Sample · No checks reported");
}

#[test]
fn a_permission_prompt_offers_allow_and_deny_as_enter_and_escape() {
    let replies = quick_replies(CLAUDE_EDIT);
    assert_eq!(replies, vec![QuickReply::Allow, QuickReply::Deny]);
    assert_eq!(replies[0].label(), "Allow");
    assert_eq!(replies[0].bytes(), b"\r".to_vec());
    assert_eq!(replies[1].label(), "Deny");
    assert_eq!(replies[1].bytes(), b"\x1b".to_vec());
    assert!(prompt_line(CLAUDE_EDIT).contains("backoff"));
}

#[test]
fn a_menu_offers_its_numbered_rows_and_types_the_digit() {
    let replies = quick_replies(MODEL_MENU);
    let labels: Vec<String> = replies.iter().map(QuickReply::label).collect();
    assert_eq!(labels, vec!["1. Default", "2. Sonnet", "3. Haiku"]);
    assert_eq!(replies[1].bytes(), b"2".to_vec());
    assert_eq!(prompt_line(MODEL_MENU), "Select model");
}

#[test]
fn a_screen_with_no_question_says_it_waits_and_offers_nothing() {
    assert_eq!(prompt_line("plain output"), WAITING_TEXT);
    assert!(quick_replies("plain output").is_empty());
}

#[test]
fn only_waiting_panes_are_listed_in_pane_order() {
    let rows = vec![
        NeedsRow {
            pane: 4,
            title: "Second".to_string(),
            kind: Kind::Claude,
            waiting: true,
            tail: CLAUDE_EDIT.to_string(),
        },
        NeedsRow {
            pane: 1,
            title: "Busy".to_string(),
            kind: Kind::Codex,
            waiting: false,
            tail: String::new(),
        },
        NeedsRow {
            pane: 2,
            title: "First".to_string(),
            kind: Kind::Claude,
            waiting: true,
            tail: MODEL_MENU.to_string(),
        },
    ];
    let items = needs_items(&rows);
    let panes: Vec<usize> = items.iter().map(|item| item.pane).collect();
    assert_eq!(panes, vec![4, 2]);
    assert_eq!(items[1].prompt, "Select model");
}

#[test]
fn preview_keeps_the_last_two_non_empty_lines_with_trailing_space_removed() {
    let rows: Vec<String> = ["first", "", "second   ", "   ", "third"]
        .iter()
        .map(|row| row.to_string())
        .collect();
    assert_eq!(
        preview_lines(&rows),
        vec!["second".to_string(), "third".to_string()]
    );
    assert!(preview_lines(&[]).is_empty());
}

#[test]
fn preview_reads_only_the_bottom_rows_of_the_screen() {
    let mut rows = vec!["old output".to_string()];
    rows.extend(std::iter::repeat_n(String::new(), 20));
    assert!(preview_lines(&rows).is_empty());
}

fn scratch_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("dawsha-home-board-{tag}-{}", std::process::id()))
}

#[test]
fn pull_requests_need_a_data_folder_to_be_read() {
    let load = load_pull_requests(None, &[]);
    assert!(load.listed.is_empty());
    assert!(load.error.is_some());
}

#[test]
fn with_no_projects_the_read_lists_nothing_and_reports_no_error() {
    let dir = scratch_dir("empty");
    std::fs::create_dir_all(&dir).expect("temp folder");
    let load = load_pull_requests(Some(dir.as_path()), &[]);
    assert!(load.listed.is_empty());
    assert!(load.error.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
