//! Window-level review composer messages and the view model rendered by the Delivery PR detail page.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::delivery_detail::{detail_view, DetailPane};
use dawsha_desktop::delivery_review::{
    actionable, parse_patch, submit_plan, without_sent, Confirm, Draft, ReviewMsg, Target,
    REQUEST_CHANGES_TEXT,
};
use dawsha_desktop::delivery_ui::{DeliveryMsg, DeliveryState};
use dawsha_desktop::settings::Settings;
use dawsha_devops::model::{LineAnchor, ProviderKind, ReviewVote, Side};
use dawsha_devops::model::{
    Pipeline, PipelineStatus, PullRequest, PullRequestDetail, ReviewComment, ReviewFile,
    ReviewThread,
};
use dawsha_devops::runtime::DevopsAction;
use iced::widget::text_editor::{Action, Edit};

fn detail() -> PullRequestDetail {
    PullRequestDetail {
        pull: PullRequest {
            id: 42,
            title: "Arabic review title إصلاح".into(),
            url: "https://example.test/pull/42".into(),
            description: String::new(),
            author: "Nour".into(),
            is_mine: false,
            branch: "feature/review".into(),
            target: "main".into(),
            head_sha: "0123456789abcdef0123456789abcdef01234567".into(),
            pipeline: PipelineStatus::Running,
            reviewers: Vec::new(),
            waiting_on_me: true,
            new_comments: 2,
            last_comment_by_me: false,
            unread_since_mine: 2,
            notices: Vec::new(),
            work_items: Vec::new(),
        },
        files: vec![ReviewFile {
            path: "src/رسالة.ts".into(),
            patch: "@@ -1 +1 @@\n-old\n+new".into(),
            too_large: false,
        }],
        threads: vec![ReviewThread {
            id: "thread-1".into(),
            anchor: None,
            outdated: false,
            resolved: false,
            comments: vec![ReviewComment {
                id: "comment-1".into(),
                author: "Sara".into(),
                text: "Please check this".into(),
                date: String::new(),
            }],
        }],
        pipelines: vec![Pipeline {
            id: "pipeline-7".into(),
            name: "Linux checks".into(),
            status: PipelineStatus::Failed,
            rerunnable: true,
        }],
    }
}

fn open_app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    let mut pane = DetailPane::loading("C:\\Work\\repo", 42, Some(ProviderKind::Github));
    pane.view = Some(detail_view(&detail(), Some(ProviderKind::Github)));
    app.delivery.detail = Some(pane);
    app
}

fn review(app: &mut App, message: ReviewMsg) {
    drop(app::update(
        app,
        Msg::Delivery(DeliveryMsg::Review(message)),
    ));
}

fn write(app: &mut App, target: Target, text: &str) {
    review(app, ReviewMsg::Compose(target));
    review(
        app,
        ReviewMsg::Edit(Action::Edit(Edit::Paste(std::sync::Arc::new(text.into())))),
    );
    review(app, ReviewMsg::SaveDraft);
}

fn pane(app: &App) -> &DetailPane {
    app.delivery.detail.as_ref().expect("open review")
}

fn line() -> Target {
    Target::Line(LineAnchor {
        path: "src/رسالة.ts".into(),
        line: 1,
        side: Side::Right,
    })
}

#[test]
fn a_patch_is_read_into_numbered_lines() {
    let hunks = parse_patch("@@ -3,2 +3,2 @@ fn x\n same\n-old\n+new");
    assert_eq!(hunks[0].title, "Lines 3–4");
    let numbers: Vec<_> = hunks[0].lines.iter().map(|l| (l.old, l.new)).collect();
    assert_eq!(
        numbers,
        [(Some(3), Some(3)), (Some(4), None), (None, Some(4))]
    );
}

#[test]
fn a_vote_sends_each_comment_once_and_keeps_what_was_typed_since() {
    let mut app = open_app();
    write(&mut app, line(), "يرجى تحديث هذا السطر");
    write(&mut app, Target::Overall, "Looks close");
    write(&mut app, Target::Reply("thread-1".into()), "Done");
    review(&mut app, ReviewMsg::AskSubmit(ReviewVote::Approve));
    assert_eq!(
        pane(&app).confirm,
        Some(Confirm::Submit(ReviewVote::Approve))
    );

    let drafts = pane(&app).drafts.clone();
    let plan = submit_plan(
        Some(ProviderKind::Github),
        ReviewVote::Approve,
        "abc",
        &drafts,
    );
    assert_eq!(plan.len(), 2, "one review, then the reply");
    assert!(matches!(
        &plan[0].0,
        DevopsAction::Review { comments, text, .. } if comments.len() == 1 && text == "Looks close"
    ));
    assert!(matches!(&plan[1].0, DevopsAction::Reply { thread_id, .. } if thread_id == "thread-1"));

    write(&mut app, Target::Overall, " and one more thing");
    let request = pane(&app).action_request;
    review(
        &mut app,
        ReviewMsg::Sent {
            folder: "C:\\Work\\repo".into(),
            number: 42,
            request,
            sent: drafts.clone(),
            result: Ok(()),
        },
    );
    let left = &pane(&app).drafts;
    assert_eq!(left.len(), 1, "only the changed comment stays");
    assert_eq!(left[0].target, Target::Overall);
    assert!(without_sent(&drafts, &drafts).is_empty());
}

#[test]
fn an_open_comment_box_or_an_empty_request_for_changes_blocks_the_vote() {
    let mut app = open_app();
    review(&mut app, ReviewMsg::AskSubmit(ReviewVote::RequestChanges));
    assert_eq!(pane(&app).confirm, None);
    assert_eq!(
        pane(&app).action_notice.as_deref(),
        Some(REQUEST_CHANGES_TEXT)
    );
    review(&mut app, ReviewMsg::Compose(Target::Overall));
    review(&mut app, ReviewMsg::Edit(Action::Edit(Edit::Insert('x'))));
    review(&mut app, ReviewMsg::AskSubmit(ReviewVote::Approve));
    assert_eq!(pane(&app).confirm, None);
}

#[test]
fn drafts_come_back_after_leaving_and_the_board_gets_you_back() {
    let mut app = open_app();
    app.layout = Layout::Delivery;
    if let Some(open) = app.delivery.detail.as_mut() {
        open.from_board = true;
    }
    write(&mut app, Target::Overall, "Kept");
    drop(app::update(
        &mut app,
        Msg::Delivery(DeliveryMsg::CloseDetail),
    ));
    assert_eq!(app.layout, Layout::TeamBoard);
    let kept: &Vec<Draft> = &app.delivery.kept_drafts[&("C:\\Work\\repo".to_string(), 42)].0;
    assert_eq!(kept.len(), 1);
}

#[test]
fn plain_github_comments_offer_no_thread_actions() {
    assert!(!actionable(Some(ProviderKind::Github), "issue-12"));
    assert!(!actionable(Some(ProviderKind::Github), "review-7"));
    assert!(actionable(Some(ProviderKind::Github), "PRRT_abc"));
    assert!(actionable(Some(ProviderKind::Azure), "12"));
}

#[test]
fn review_request_ids_keep_increasing_when_the_same_pr_is_reopened() {
    let mut state = DeliveryState::default();
    let first = state.next_review_request();
    let reopened = DetailPane::loading(
        "C:\\Work\\repo",
        42,
        Some(dawsha_devops::model::ProviderKind::Github),
    );
    assert_eq!(reopened.action_request, 0);
    let next = state.next_review_request();
    assert!(next > first);
}
