use dawsha_desktop::delivery_detail::{
    byline, detail_view, join_names, pipeline_sentence, review_sentence, thread_location,
    DetailPane,
};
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
fn a_pull_request_nobody_is_asked_to_review_says_so() {
    assert_eq!(review_sentence(&[]), "No reviewers yet");
}

#[test]
fn one_approval_reads_as_a_sentence() {
    let reviewers = [reviewer("Ana", ReviewerVote::Approve, false)];
    assert_eq!(review_sentence(&reviewers), "Ana approved");
}

#[test]
fn requested_changes_come_before_approvals_and_waiting_names_come_last() {
    let reviewers = [
        reviewer("Ben", ReviewerVote::Approve, false),
        reviewer("Ana", ReviewerVote::RequestChanges, false),
        reviewer("Cy", ReviewerVote::Waiting, false),
    ];
    assert_eq!(
        review_sentence(&reviewers),
        "Ana asked for changes · Ben approved · waiting on Cy"
    );
}

#[test]
fn my_own_review_request_is_named_first_and_i_am_called_you() {
    let reviewers = [
        reviewer("Ana", ReviewerVote::Approve, false),
        reviewer("Me", ReviewerVote::Waiting, true),
    ];
    assert_eq!(
        review_sentence(&reviewers),
        "Your review is requested · Ana approved"
    );
    let mine = [reviewer("Me", ReviewerVote::Approve, true)];
    assert_eq!(review_sentence(&mine), "You approved");
}

#[test]
fn an_unnamed_reviewer_is_someone() {
    let reviewers = [reviewer("", ReviewerVote::Comment, false)];
    assert_eq!(review_sentence(&reviewers), "Someone commented");
}

#[test]
fn names_past_three_collapse_into_a_count() {
    let names: Vec<String> = ["Ana", "Ben", "Cy", "Dana"].map(String::from).to_vec();
    assert_eq!(join_names(&names, 3), "Ana, Ben and 2 others");
    let three: Vec<String> = ["Ana", "Ben", "Cy"].map(String::from).to_vec();
    assert_eq!(join_names(&three, 3), "Ana, Ben and Cy");
    assert_eq!(join_names(&[], 3), "");
}

#[test]
fn arabic_names_survive_the_sentence() {
    let reviewers = [reviewer("نور", ReviewerVote::Approve, false)];
    assert_eq!(review_sentence(&reviewers), "نور approved");
}

#[test]
fn pipeline_sentences_match_the_electron_wording() {
    assert_eq!(
        pipeline_sentence(PipelineStatus::Failed),
        "The pipeline failed"
    );
    assert_eq!(pipeline_sentence(PipelineStatus::Passed), "Checks passed");
    assert_eq!(
        pipeline_sentence(PipelineStatus::Running),
        "Checks are running"
    );
    assert_eq!(
        pipeline_sentence(PipelineStatus::Unknown),
        "No pipeline has run"
    );
}

#[test]
fn a_thread_says_where_it_sits() {
    assert_eq!(
        thread_location(&thread("t", Some(7), false, false)),
        "on line 7"
    );
    assert_eq!(
        thread_location(&thread("t", Some(7), true, false)),
        "on an older version of src/sender.rs:7"
    );
    assert_eq!(thread_location(&thread("t", None, false, false)), "");
}

#[test]
fn the_byline_names_the_branches_and_the_provider() {
    let pr = detail(vec![], vec![]);
    assert_eq!(
        byline(&pr, Some(ProviderKind::Github)),
        "Nour wants to merge fix/sender into main · #12 on GitHub"
    );
    assert_eq!(
        byline(&pr, None),
        "Nour wants to merge fix/sender into main · #12"
    );
}

#[test]
fn an_empty_author_is_someone_in_the_byline() {
    let mut pr = detail(vec![], vec![]);
    pr.pull.author = String::new();
    assert!(byline(&pr, None).starts_with("Someone wants to merge"));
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

#[test]
fn an_unnamed_thread_author_falls_back_to_someone_and_arabic_text_is_kept() {
    let mut open = thread("t", None, false, false);
    open.comments = vec![comment("", "يرجى تغيير الاسم")];
    let view = detail_view(&detail(vec![], vec![open]), None);
    assert_eq!(view.threads[0].heading, "Thread by someone");
    assert_eq!(view.threads[0].comments[0].author, "Someone");
    assert_eq!(view.threads[0].comments[0].text, "يرجى تغيير الاسم");
}

#[test]
fn a_pane_loads_empty_until_the_read_returns() {
    let pane = DetailPane::loading("C:/Work/app", 12, Some(ProviderKind::Github));
    assert_eq!(pane.folder, "C:/Work/app");
    assert_eq!(pane.number, 12);
    assert!(pane.view.is_none());
    assert!(pane.error.is_none());
}
