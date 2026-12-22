//! Headless layout of the Board, the review page and Connected accounts, filled with long and Arabic text.

use dawsha_desktop::app::{App, Msg};
use dawsha_desktop::connected_accounts_ui::ConnectedAccountsState;
use dawsha_desktop::delivery_detail::{detail_view, DetailPane};
use dawsha_desktop::delivery_load::DevopsSnapshot;
use dawsha_desktop::settings::{Settings, Theme};
use dawsha_desktop::team_board_ui::{BoardProject, BoardTab, TeamBoardData};
use dawsha_desktop::theme::palette;
use dawsha_desktop::view;
use dawsha_devops::model::{
    AccountState, AccountStatus, LineAnchor, PipelineStatus, ProviderKind, PullRequest,
    PullRequestDetail, ReviewComment, ReviewFile, ReviewThread, Side, WorkItem,
};
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{Element, Pixels, Size};

const LONG: &str = "A very long pull request title that goes on and on until it cannot possibly fit on one line of any window at all";
const ARABIC: &str = "إصلاح ترجمة شاشة تسجيل الدخول";

fn pull(id: u64, title: &str) -> PullRequest {
    PullRequest {
        id,
        title: title.into(),
        url: format!("https://example.test/pull/{id}"),
        description: String::new(),
        author: "Nour Abdelrahman".into(),
        is_mine: false,
        branch: "feature/a-rather-long-branch-name-for-the-review".into(),
        target: "main".into(),
        head_sha: "abc".into(),
        pipeline: PipelineStatus::Failed,
        reviewers: Vec::new(),
        waiting_on_me: true,
        new_comments: 2,
        last_comment_by_me: false,
        unread_since_mine: 2,
        notices: Vec::new(),
        work_items: Vec::new(),
    }
}

fn lay(element: Element<'_, Msg>, width: f32) -> Node {
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("headless renderer");
    let mut element = element;
    let mut tree = Tree::new(&element);
    element.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &Limits::new(Size::ZERO, Size::new(width, 800.0)),
    )
}

/// Nothing reaches past the window, and no two neighbours overlap.
fn check(node: &Node, left: f32, width: f32, name: &str) {
    let bounds = node.bounds();
    let start = left + bounds.x;
    assert!(
        start + bounds.width <= width + 0.5,
        "{name} at {width}: something ends at {}",
        start + bounds.width
    );
    let children = node.children();
    for (index, a) in children.iter().enumerate() {
        for b in &children[index + 1..] {
            let (a, b) = (a.bounds(), b.bounds());
            let x = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
            let y = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
            // A stack lays its layers at one origin on purpose (the icon inside the search box).
            let stacked = a.x == b.x && a.y == b.y;
            assert!(
                stacked || x <= 0.5 || y <= 0.5,
                "{name} at {width}: {a:?} over {b:?}"
            );
        }
    }
    check_centres(node, width, name);
    for child in children {
        check(child, start, width, name);
    }
}

/// Controls standing side by side on one bar share a centre line.
fn check_centres(node: &Node, width: f32, name: &str) {
    let children: Vec<_> = node
        .children()
        .iter()
        .map(Node::bounds)
        .filter(|bounds| bounds.width > 0.0 && bounds.height > 0.0)
        .collect();
    // Controls are 32 px at most, the Board's header 54. A taller child is a wrapped text column, not a control.
    let controls = children.iter().all(|child| child.height <= 32.0)
        || children.iter().any(|child| child.height == 54.0);
    let beside = children.len() > 1
        && controls
        && children
            .windows(2)
            .all(|pair| pair[0].x + pair[0].width <= pair[1].x + 0.5);
    if !beside {
        return;
    }
    let centre = children[0].y + children[0].height / 2.0;
    for bounds in &children[1..] {
        let other = bounds.y + bounds.height / 2.0;
        assert!(
            (centre - other).abs() <= 1.0,
            "{name} at {width}: a bar has centres {centre} and {other} in {children:?}"
        );
    }
}

fn board_app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    let item = WorkItem {
        id: 9,
        title: ARABIC.into(),
        state: "Active".into(),
        description: LONG.into(),
        criteria: ARABIC.into(),
        iteration: Some("Product\\Sprint 4".into()),
        item_type: Some("User Story".into()),
        url: Some("https://example.test/9".into()),
        assigned_to: Some("Nour".into()),
        mine: Some(true),
        pull_requests: Vec::new(),
    };
    let project = |id: &str| BoardProject {
        id: id.into(),
        name: "A project with a long name".into(),
        folder: "C:\\x".into(),
        provider: ProviderKind::Azure,
        prs: vec![pull(1, LONG), pull(2, ARABIC)],
        items: vec![item.clone()],
        deployments: Vec::new(),
        error: (id == "b").then(|| "The read timed out.".to_string()),
    };
    app.team_board.data = Some(TeamBoardData {
        projects: vec![project("a"), project("b")],
        error: None,
        note: Some("Not read because the folder is missing: old.".into()),
    });
    app.team_board.expanded = Some(("a".into(), 9));
    app.team_board.detail = Some(item);
    app
}

fn review_app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    let detail = PullRequestDetail {
        pull: pull(3, LONG),
        files: vec![ReviewFile {
            path: "src/a/very/deep/folder/tree/with/a/component_with_a_long_name.ts".into(),
            patch: format!("@@ -1,2 +1,2 @@\n {ARABIC}\n-old\n+{LONG}"),
            too_large: false,
        }],
        threads: vec![ReviewThread {
            id: "t".into(),
            anchor: Some(LineAnchor {
                path: "src/a/very/deep/folder/tree/with/a/component_with_a_long_name.ts".into(),
                line: 2,
                side: Side::Right,
            }),
            outdated: false,
            resolved: false,
            comments: vec![ReviewComment {
                id: "c".into(),
                author: "Sara".into(),
                text: LONG.into(),
                date: "today".into(),
            }],
        }],
        pipelines: Vec::new(),
    };
    let mut pane = DetailPane::loading("C:\\x", 3, Some(ProviderKind::Github));
    pane.view = Some(detail_view(&detail, Some(ProviderKind::Github)));
    pane.selected = detail.files[0].path.clone();
    app.delivery.detail = Some(pane);
    app
}

fn accounts_app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    let account = AccountStatus {
        provider: ProviderKind::Azure,
        host: "dev.azure.com".into(),
        org: Some("An organisation with a long name".into()),
        state: AccountState::SignedOut,
        account: None,
        via: None,
        command: Some("az devops login --organization https://dev.azure.com/example".into()),
        has_token: true,
        invalid_token: false,
    };
    app.connected_accounts = ConnectedAccountsState {
        menu_for: Some(account.clone()),
        snapshot: Some(DevopsSnapshot {
            accounts: vec![account],
            projects: Vec::new(),
            note: None,
        }),
        checked_at: Some("3:05 PM".into()),
        ..ConnectedAccountsState::default()
    };
    app
}

#[test]
fn the_board_review_page_and_accounts_fit_their_window() {
    let mut board = board_app();
    let review = review_app();
    let accounts = accounts_app();
    for theme in [Theme::Midnight, Theme::Paper] {
        let palette = palette(theme, Settings::default().accent);
        for width in [900.0, 1280.0, 1600.0] {
            for tab in [BoardTab::PullRequests, BoardTab::Items] {
                board.team_board.tab = tab;
                let node = lay(view::team_board::view(&board, palette), width);
                check(&node, 0.0, width, "board");
            }
            let page = view::delivery::delivery_view(&review.delivery, "C:\\x", palette, false);
            check(&lay(page, width), 0.0, width, "review");
            let section = view::connected_accounts::section(&accounts, palette);
            check(&lay(section, width.min(720.0)), 0.0, width, "accounts");
        }
    }
}
