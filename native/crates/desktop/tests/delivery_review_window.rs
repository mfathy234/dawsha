//! Window-level review composer messages and the view model rendered by the Delivery PR detail page.

use dawsha_desktop::delivery_detail::{
    apply_review_input, detail_view, review_view_model, DetailPane,
};
use dawsha_desktop::delivery_ui::DeliveryMsg;
use dawsha_desktop::delivery_ui::DeliveryState;
use dawsha_devops::model::{
    Pipeline, PipelineStatus, PullRequest, PullRequestDetail, ReviewComment, ReviewFile,
    ReviewThread,
};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(1);

fn temporary_folder() -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "dawsha-review-window-{}-{}",
        std::process::id(),
        NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&folder).expect("create isolated review folder");
    folder
}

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

#[test]
fn detail_window_messages_update_the_review_model_without_losing_arabic_text() {
    let folder = temporary_folder();
    let mut pane = DetailPane::loading(
        &folder.to_string_lossy(),
        42,
        Some(dawsha_devops::model::ProviderKind::Github),
    );
    let detail = detail();
    pane.view = Some(detail_view(
        &detail,
        Some(dawsha_devops::model::ProviderKind::Github),
    ));

    assert!(apply_review_input(
        &mut pane,
        DeliveryMsg::ReviewReplyThread("thread-1".into())
    ));
    assert!(apply_review_input(
        &mut pane,
        DeliveryMsg::ReviewReplyText("أوافق على هذا التغيير".into())
    ));
    assert!(apply_review_input(
        &mut pane,
        DeliveryMsg::ReviewLinePath("src/رسالة.ts".into())
    ));
    assert!(apply_review_input(
        &mut pane,
        DeliveryMsg::ReviewLineNumber("8".into())
    ));
    assert!(apply_review_input(
        &mut pane,
        DeliveryMsg::ReviewLineSide(dawsha_devops::model::Side::Left)
    ));
    assert!(apply_review_input(
        &mut pane,
        DeliveryMsg::ReviewLineText("يرجى تحديث هذا السطر".into())
    ));

    let model = review_view_model(&pane);
    assert_eq!(pane.reply_text, "أوافق على هذا التغيير");
    assert_eq!(pane.line_path, "src/رسالة.ts");
    assert_eq!(pane.line_text, "يرجى تحديث هذا السطر");
    assert_eq!(model.reply_target, "Replying to thread thread-1");
    assert!(model.can_reply);
    assert!(model.can_refresh_threads);
    assert_eq!(model.threads, vec![("thread-1".into(), false)]);
    assert_eq!(
        model.rerunnable,
        vec![("pipeline-7".into(), "Linux checks".into())]
    );
    assert_eq!(model.changed_files, vec!["src/رسالة.ts"]);
    assert_eq!(pane.line_side, dawsha_devops::model::Side::Left);

    fs::remove_dir_all(folder).expect("remove isolated review folder");
}

#[test]
fn detail_window_disables_actions_while_provider_work_is_pending() {
    let folder = temporary_folder();
    let mut pane = DetailPane::loading(
        &folder.to_string_lossy(),
        42,
        Some(dawsha_devops::model::ProviderKind::Github),
    );
    pane.view = Some(detail_view(
        &detail(),
        Some(dawsha_devops::model::ProviderKind::Github),
    ));
    pane.action_busy = true;
    let model = review_view_model(&pane);
    assert!(model.busy);
    assert!(!model.can_refresh_threads);
    assert!(!model.can_reply);
    fs::remove_dir_all(folder).expect("remove isolated review folder");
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
