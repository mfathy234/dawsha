//! The keys of an open review, going to a pull request's session, the page that did not open and the Board's rows.

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, Layout, Msg, PaneGitStatus, SettingsSection};
use dawsha_desktop::delivery_detail::{detail_view, DetailPane};
use dawsha_desktop::delivery_review::{Confirm, ReviewMsg, Target};
use dawsha_desktop::delivery_ui::DeliveryMsg;
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::team_board_ui::detail_line;
use dawsha_devops::model::{
    LineAnchor, PipelineStatus, ProviderKind, PullRequest, PullRequestDetail, ReviewComment,
    ReviewFile, ReviewThread, ReviewVote, Side,
};
use dawsha_git::{GitStatusInfo, RepoStatus};
use dawsha_supervisor::pane_env::Launch;
use iced::keyboard::{self, key::Named, Key, Modifiers};

const FOLDER: &str = "C:\\work\\repo";

fn detail(files: &[&str]) -> PullRequestDetail {
    let thread = |id: &str, path: Option<&str>, line: u64| ReviewThread {
        id: id.into(),
        anchor: path.map(|path| LineAnchor {
            path: path.into(),
            line,
            side: Side::Right,
        }),
        outdated: false,
        resolved: true,
        comments: vec![ReviewComment {
            id: format!("{id}-c"),
            author: "Maya".into(),
            text: "Please".into(),
            date: String::new(),
        }],
    };
    PullRequestDetail {
        pull: PullRequest {
            id: 42,
            title: "Make retries safe".into(),
            url: "https://example.test/pull/42".into(),
            description: String::new(),
            author: "Alex".into(),
            is_mine: false,
            branch: "feature/retry".into(),
            target: "main".into(),
            head_sha: "abc".into(),
            pipeline: PipelineStatus::Passed,
            reviewers: Vec::new(),
            waiting_on_me: true,
            new_comments: 0,
            last_comment_by_me: false,
            unread_since_mine: 0,
            notices: Vec::new(),
            work_items: Vec::new(),
        },
        files: files
            .iter()
            .map(|path| ReviewFile {
                path: (*path).into(),
                patch: "@@ -1 +1,3 @@\n a\n+b\n+c".into(),
                too_large: false,
            })
            .collect(),
        threads: vec![
            thread("second", Some("b.ts"), 2),
            thread("first", Some("a.ts"), 3),
            thread("general", None, 0),
        ],
        pipelines: Vec::new(),
    }
}

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    let mut pane = DetailPane::loading(FOLDER, 42, Some(ProviderKind::Github));
    let view = detail_view(&detail(&["a.ts", "b.ts"]), Some(ProviderKind::Github));
    pane.collapsed = view
        .threads
        .iter()
        .map(|thread| thread.id.clone())
        .collect();
    pane.view = Some(view);
    pane.selected = "a.ts".into();
    app.delivery.detail = Some(pane);
    app.layout = Layout::Delivery;
    app
}

fn key_with(app: &mut App, key: Key, modifiers: Modifiers) {
    drop(app::update(
        app,
        Msg::Key(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }),
    ));
}

fn letter(app: &mut App, letter: &str) {
    key_with(app, Key::Character(letter.into()), Modifiers::default());
}

fn pane(app: &App) -> &DetailPane {
    app.delivery.detail.as_ref().expect("review")
}

fn review(app: &mut App, message: ReviewMsg) {
    drop(app::update(
        app,
        Msg::Delivery(DeliveryMsg::Review(message)),
    ));
}

#[test]
fn a_asks_to_approve_as_the_button_does_and_c_opens_the_overall_comment() {
    let mut by_key = app();
    let mut by_button = app();
    letter(&mut by_key, "a");
    review(&mut by_button, ReviewMsg::AskSubmit(ReviewVote::Approve));
    assert_eq!(
        pane(&by_key).confirm,
        Some(Confirm::Submit(ReviewVote::Approve))
    );
    assert_eq!(pane(&by_key).confirm, pane(&by_button).confirm);

    let mut app = app();
    letter(&mut app, "c");
    let composer = pane(&app).composer.as_ref().expect("comment box");
    assert_eq!(composer.target, Target::Overall);
}

#[test]
fn n_and_p_walk_the_threads_round_choosing_the_file_and_unfolding() {
    let mut app = app();
    let at = |app: &App| {
        let pane = pane(app);
        (
            pane.thread.clone().unwrap_or_default(),
            pane.selected.clone(),
        )
    };
    letter(&mut app, "n");
    assert_eq!(
        at(&app),
        ("general".into(), "a.ts".into()),
        "no file sorts first"
    );
    letter(&mut app, "n");
    assert_eq!(at(&app), ("first".into(), "a.ts".into()));
    assert!(!pane(&app).collapsed.contains("first"));
    letter(&mut app, "n");
    assert_eq!(at(&app), ("second".into(), "b.ts".into()));
    letter(&mut app, "n");
    assert_eq!(at(&app).0, "general", "wraps");
    letter(&mut app, "p");
    assert_eq!(at(&app).0, "second");

    let mut fresh = self::app();
    letter(&mut fresh, "p");
    assert_eq!(at(&fresh).0, "second", "p starts at the end");
}

/// What any of the review keys would have changed.
fn touched(app: &App) -> bool {
    let pane = pane(app);
    pane.thread.is_some()
        || pane.cursor.is_some()
        || matches!(pane.confirm, Some(Confirm::Submit(_)))
        || pane
            .composer
            .as_ref()
            .is_some_and(|draft| draft.target == Target::Overall)
}

fn press_all(app: &mut App, modifiers: Modifiers) {
    for name in ["n", "p", "a", "c"] {
        key_with(app, Key::Character(name.into()), modifiers);
    }
    key_with(app, Key::Named(Named::ArrowDown), modifiers);
    key_with(app, Key::Named(Named::Enter), modifiers);
}

#[test]
fn no_review_key_acts_behind_something_else_or_with_a_modifier() {
    type Guard = (&'static str, fn(&mut App));
    let guards: [Guard; 11] = [
        ("a text box", |app| {
            review(app, ReviewMsg::Compose(Target::Reply("first".into())))
        }),
        ("a confirmation", |app| {
            review(app, ReviewMsg::AskRerun("p".into()))
        }),
        ("Settings", |app| app.show_settings = true),
        ("the view menu", |app| app.show_view_menu = true),
        ("the new session menu", |app| app.show_new = true),
        ("the folder menu", |app| app.show_folders = true),
        ("the pull request menu", |app| {
            app.pr_watch.menu = Some("1".into())
        }),
        ("the clipboard", |app| app.clips.open = true),
        ("a busy page", |app| {
            if let Some(pane) = app.delivery.detail.as_mut() {
                pane.action_busy = true;
            }
        }),
        ("the create form", |app| app.delivery.pr_tool.open = true),
        ("another layout", |app| app.layout = Layout::Home),
    ];
    for (name, guard) in guards {
        let mut app = app();
        guard(&mut app);
        press_all(&mut app, Modifiers::default());
        assert!(!touched(&app), "{name}");
    }
    for modifiers in [Modifiers::CTRL, Modifiers::ALT, Modifiers::LOGO] {
        let mut app = app();
        press_all(&mut app, modifiers);
        assert!(!touched(&app), "{modifiers:?}");
    }
    let mut free = app();
    press_all(&mut free, Modifiers::default());
    assert!(touched(&free));
}

fn session(cwd: &str) -> Pane {
    let mut pane = Pane::new(
        Snapshot {
            session: SessionId(7),
            generation: 1,
            seq: 0,
            cols: 20,
            rows: 1,
            lines: vec![String::new()],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        },
        Kind::Claude,
    );
    pane.launch = Some(Launch {
        pid: 1,
        started_at: 1,
        cwd: cwd.into(),
    });
    pane
}

/// The status of a session's folder, kept as the app keeps it: under the root git reports.
fn on_branch(app: &mut App, cwd: &str, branch: &str) {
    let root = cwd.replace('\\', "/");
    app.pane_git_roots.insert(cwd.into(), root.clone());
    app.pane_git_status.insert(
        root.clone(),
        PaneGitStatus::Ready(RepoStatus {
            root,
            info: GitStatusInfo {
                branch: Some(branch.into()),
                ..GitStatusInfo::default()
            },
        }),
    );
}

#[test]
fn a_pull_request_with_a_session_goes_to_it_and_starts_no_other() {
    let worktree = "C:\\work\\repo-preset-ab12";
    let mut app = app();
    app.panes.push(session("C:\\elsewhere"));
    app.panes.push(session(worktree));
    assert_eq!(app.pr_session(FOLDER, 42), None, "the branch is not known");
    on_branch(&mut app, worktree, "preset/pr-421-ab12");
    assert_eq!(app.pr_session(FOLDER, 42), None, "another pull request");
    on_branch(&mut app, worktree, "preset/pr-42-ab12");
    assert_eq!(app.pr_session(FOLDER, 42), Some(1));
    assert_eq!(
        app.pr_session("C:\\work\\other", 42),
        None,
        "another project"
    );
    drop(app::update(
        &mut app,
        Msg::Delivery(DeliveryMsg::StartPullRequest),
    ));
    assert!(app.delivery.pr_choice.is_none(), "nothing is started");
    assert_eq!(app.focused, 1);
    assert!(matches!(app.layout, Layout::Grid | Layout::Focus));
}

#[test]
fn a_page_that_did_not_open_is_read_again() {
    let mut app = app();
    if let Some(pane) = app.delivery.detail.as_mut() {
        pane.view = None;
        pane.error = Some("No answer".into());
        pane.url = "https://example.test/pull/42".into();
        pane.from_board = true;
    }
    review(&mut app, ReviewMsg::Retry);
    let pane = pane(&app);
    assert!(pane.error.is_none() && pane.view.is_none() && pane.from_board);
    assert_eq!(pane.url, "https://example.test/pull/42");
    assert_eq!((pane.folder.as_str(), pane.number), (FOLDER, 42));
}

#[test]
fn a_file_that_disappears_takes_its_cursor_and_hover_with_it() {
    let mut app = app();
    let at = LineAnchor {
        path: "a.ts".into(),
        line: 2,
        side: Side::Right,
    };
    if let Some(pane) = app.delivery.detail.as_mut() {
        pane.cursor = Some(at.clone());
        pane.hovered = Some(at);
        pane.action_request = 9;
    }
    drop(app::update(
        &mut app,
        Msg::Delivery(DeliveryMsg::ReviewDetailRead {
            folder: FOLDER.into(),
            number: 42,
            request: 9,
            result: Ok(Box::new(detail(&["b.ts"]))),
        }),
    ));
    let pane = pane(&app);
    assert_eq!(pane.selected, "b.ts");
    assert!(pane.cursor.is_none() && pane.hovered.is_none());
}

#[test]
fn each_part_of_a_row_detail_is_isolated_so_the_order_holds() {
    let line = detail_line(&["#43".into(), "نور".into(), "Smoke".into()]);
    assert_eq!(
        line,
        "\u{2068}#43\u{2069} · \u{2068}نور\u{2069} · \u{2068}Smoke\u{2069}"
    );
}

#[test]
fn connected_accounts_has_its_own_settings_section() {
    let mut app = app();
    drop(app::update(&mut app, Msg::OpenConnectedAccounts));
    assert!(app.show_settings);
    assert_eq!(app.settings_section, SettingsSection::ConnectedAccounts);
    drop(app::update(&mut app, Msg::OpenConnectedAccounts));
    assert!(app.show_settings, "it does not close them");
}

#[test]
fn a_pull_request_action_closes_the_pane_menu_it_came_from() {
    use dawsha_desktop::app::sidebar::Menu;
    use dawsha_desktop::pr_watch_ui::PrWatchMsg;
    let mut app = app();
    app.sidebar.menu = Some(Menu::Pane(7, 100.0, 100.0));
    drop(app::update(&mut app, Msg::PrWatch(PrWatchMsg::Due)));
    assert!(
        app.sidebar.menu.is_some(),
        "a background check leaves it open"
    );
    drop(app::update(
        &mut app,
        Msg::PrWatch(PrWatchMsg::ToggleMenu("7".into())),
    ));
    assert!(app.sidebar.menu.is_none());
    assert_eq!(app.pr_watch.menu.as_deref(), Some("7"));
}
