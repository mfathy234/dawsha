//! What the review page and the Board gained on their second pass, and the behaviour the first pass left untested.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::connected_accounts_ui::{apply, ConnectedAccountsMsg, ConnectedAccountsState};
use dawsha_desktop::delivery_detail::{detail_view, DetailPane};
use dawsha_desktop::delivery_load::DevopsSnapshot;
use dawsha_desktop::delivery_review::{changed_ranges, parse_patch, split_rows, ReviewMsg, Target};
use dawsha_desktop::delivery_ui::DeliveryMsg;
use dawsha_desktop::pr_watch_ui::{menu_position, merge_ask, with_admin, PrWatchMsg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::team_board_text::{linked_pr_text, work_short_label};
use dawsha_desktop::team_board_ui::BoardTab;
use dawsha_desktop::team_board_ui::{BoardProject, TeamBoardData, TeamBoardMsg};
use dawsha_devops::model::{
    PipelineStatus, ProviderKind, PullRequest, PullRequestDetail, ReviewFile, WorkItem,
};
use dawsha_devops::watch::{Bucket, WatchCheck, WatchState};
use iced::keyboard::{self, key::Named, Key};

fn pull() -> PullRequest {
    PullRequest {
        id: 42,
        title: "Make retries safe".into(),
        url: String::new(),
        description: String::new(),
        author: "Alex".into(),
        is_mine: true,
        branch: "feature/retry".into(),
        target: "main".into(),
        head_sha: "abc".into(),
        pipeline: PipelineStatus::Failed,
        reviewers: Vec::new(),
        waiting_on_me: false,
        new_comments: 0,
        last_comment_by_me: false,
        unread_since_mine: 0,
        notices: Vec::new(),
        work_items: Vec::new(),
    }
}

fn open_review() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    let detail = PullRequestDetail {
        pull: pull(),
        files: vec![ReviewFile {
            path: "src/purchase.ts".into(),
            patch: "@@ -1,3 +1,4 @@\n export function purchase() {\n-  const key = randomKey()\n+  const key = request.key\n+  return key\n }".into(),
            too_large: false,
        }],
        threads: Vec::new(),
        pipelines: Vec::new(),
    };
    let mut pane = DetailPane::loading("C:\\repo", 42, Some(ProviderKind::Github));
    pane.view = Some(detail_view(&detail, Some(ProviderKind::Github)));
    pane.selected = "src/purchase.ts".into();
    app.delivery.detail = Some(pane);
    app.layout = Layout::Delivery;
    app
}

fn review(app: &mut App, message: ReviewMsg) {
    drop(app::update(
        app,
        Msg::Delivery(DeliveryMsg::Review(message)),
    ));
}

fn press(app: &mut App, named: Named) {
    let key = Key::Named(named);
    drop(app::update(
        app,
        Msg::Key(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        }),
    ));
}

fn cursor_line(app: &App) -> Option<u64> {
    let pane = app.delivery.detail.as_ref()?;
    pane.cursor.as_ref().map(|at| at.line)
}

#[test]
fn split_rows_pair_removed_with_added_lines_and_mark_what_changed() {
    let hunks = parse_patch(
        "@@ -1,2 +1,3 @@\n-const key = randomKey()\n+const key = request.key\n+return key\n end",
    );
    let rows = split_rows(&hunks[0]);
    assert_eq!(rows.len(), 3);
    assert!(rows[0]
        .left
        .as_ref()
        .is_some_and(|side| side.mark.is_some()));
    assert!(rows[1].left.is_none() && rows[1].right.is_some());
    assert!(rows[2].left.is_some() && rows[2].right.is_some());
    assert_eq!(changed_ranges("abc", "xyz"), (None, None));
    assert_eq!(
        changed_ranges("let a = 1;", "let a = 2;"),
        (Some((8, 9)), Some((8, 9)))
    );
}

#[test]
fn the_diff_has_syntax_colours_and_can_be_shown_side_by_side() {
    let mut app = open_review();
    let view = app
        .delivery
        .detail
        .as_ref()
        .and_then(|pane| pane.view.clone());
    let line = view.expect("view").files[0].hunks[0].lines[0].clone();
    assert!(line.dark.len() > 1, "keywords and names differ in colour");
    assert!(line.light.len() > 1);
    assert!(!app.delivery.review_split);
    review(&mut app, ReviewMsg::Split(true));
    assert!(app.delivery.review_split);
}

#[test]
fn the_keyboard_walks_the_changed_lines_and_comments_on_one() {
    let mut app = open_review();
    press(&mut app, Named::ArrowDown);
    assert_eq!(cursor_line(&app), Some(2), "the removed line");
    press(&mut app, Named::ArrowDown);
    press(&mut app, Named::ArrowDown);
    assert_eq!(cursor_line(&app), Some(3));
    press(&mut app, Named::ArrowDown);
    assert_eq!(cursor_line(&app), Some(3), "stops at the last");
    press(&mut app, Named::ArrowUp);
    press(&mut app, Named::Enter);
    let composer = app
        .delivery
        .detail
        .as_ref()
        .and_then(|p| p.composer.clone());
    assert!(matches!(
        composer.map(|draft| draft.target),
        Some(Target::Line(at)) if at.line == 2
    ));
}

#[test]
fn a_linked_story_and_pull_request_are_named_on_the_row() {
    let item = WorkItem {
        item_type: Some("User Story".into()),
        ..WorkItem::default()
    };
    assert_eq!(work_short_label(item.item_type.as_deref(), 7), "Story 7");
    assert_eq!(work_short_label(None, 7), "#7");
    assert_eq!(linked_pr_text(42, Some(&pull())), "PR #42, build failed");
    assert_eq!(linked_pr_text(42, None), "PR #42");
}

#[test]
fn the_menu_stays_inside_the_terminal_area() {
    assert_eq!(
        menu_position((0.0, 0.0, 600.0), (600.0, 800.0), (300.0, 330.0)),
        (292.0, 36.0)
    );
    let (left, top) = menu_position((0.0, 600.0, 200.0), (600.0, 800.0), (300.0, 330.0));
    assert_eq!(left, 0.0);
    assert!(top + 330.0 <= 800.0, "{top}");
}

#[test]
fn a_pull_request_opened_from_the_board_is_read_alone_and_goes_back_there() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::TeamBoard;
    app.team_board.data = Some(TeamBoardData {
        projects: vec![BoardProject {
            id: "two".into(),
            name: "Same name".into(),
            folder: "C:\\two".into(),
            provider: ProviderKind::Azure,
            prs: vec![pull()],
            items: Vec::new(),
            deployments: Vec::new(),
            error: None,
        }],
        error: None,
        note: None,
    });
    drop(app::update(
        &mut app,
        Msg::TeamBoard(TeamBoardMsg::OpenPullRequest {
            project_id: "two".into(),
            id: 42,
        }),
    ));
    assert_eq!(app.layout, Layout::Delivery);
    let pane = app.delivery.detail.as_ref().expect("review");
    assert_eq!((pane.folder.as_str(), pane.number), ("C:\\two", 42));
    assert!(app.delivery.prs.is_empty());
    drop(app::update(
        &mut app,
        Msg::Delivery(DeliveryMsg::CloseDetail),
    ));
    assert_eq!(app.layout, Layout::TeamBoard);
}

fn failing() -> WatchState {
    WatchState {
        provider: None,
        pipeline: None,
        number: 12,
        title: String::new(),
        url: String::new(),
        state: "OPEN".into(),
        is_draft: false,
        head_sha: "abc".into(),
        head_ref: "feature/retry".into(),
        base_ref: "main".into(),
        merge_state: "CLEAN".into(),
        review_decision: String::new(),
        phase: "failed".into(),
        failed: vec![WatchCheck {
            name: "test".into(),
            workflow: String::new(),
            bucket: Bucket::Fail,
            link: String::new(),
            run_id: String::new(),
        }],
        failed_count: 1,
        pending: 0,
        passed: 0,
    }
}

#[test]
fn failed_checks_are_sent_once_per_commit_when_fix_ci_is_automatic() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.panes.push(common::pane("C:\\repo"));
    app.pr_watch.states.insert("1".into(), failing());
    app.pr_watch.fix_auto.insert("1".into(), String::new());
    drop(app::update(&mut app, Msg::PrWatch(PrWatchMsg::Due)));
    assert!(app.pr_watch.fixing.contains("1"));
    assert_eq!(app.pr_watch.fix_auto["1"], "abc");
    app.pr_watch.fixing.clear();
    drop(app::update(&mut app, Msg::PrWatch(PrWatchMsg::Due)));
    assert!(app.pr_watch.fixing.is_empty(), "same commit");
}

#[test]
fn an_admin_merge_is_named_in_its_confirmation_and_does_not_wait_for_review() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.panes.push(common::pane("C:\\repo"));
    app.settings
        .merge_commands
        .insert("C:\\repo".into(), "gh pr merge <n> --squash --admin".into());
    let mut waiting = failing();
    waiting.phase = "waiting".into();
    waiting.failed_count = 0;
    app.pr_watch.states.insert("1".into(), waiting.clone());
    app.pr_watch
        .projects
        .insert("C:\\repo".into(), "C:\\repo".into());
    drop(app::update(
        &mut app,
        Msg::PrWatch(PrWatchMsg::AskMerge("1".into())),
    ));
    let ask = app.pr_watch.ask.expect("asks first");
    assert!(ask.body.contains("--admin"), "{}", ask.body);
    assert_ne!(ask.body, merge_ask("1", "C:\\repo", &waiting).body);
    assert_eq!(with_admin(&waiting, true).phase, "ready");
    assert_eq!(with_admin(&waiting, false).phase, "waiting");
}

#[test]
fn the_accounts_say_when_they_were_last_checked() {
    let mut state = ConnectedAccountsState {
        request: 1,
        ..ConnectedAccountsState::default()
    };
    apply(
        &mut state,
        1,
        ConnectedAccountsMsg::Loaded {
            request: 1,
            result: Ok(DevopsSnapshot::default()),
        },
    );
    let at = state.checked_at.expect("time");
    assert!(
        at.contains(':') && (at.ends_with("AM") || at.ends_with("PM")),
        "{at}"
    );
}

mod common {
    use dawsha_core::ids::SessionId;
    use dawsha_core::snapshot::{Cursor, Snapshot};
    use dawsha_desktop::pane::{Kind, Pane};
    use dawsha_supervisor::pane_env::Launch;

    pub fn pane(folder: &str) -> Pane {
        let mut pane = Pane::new(
            Snapshot {
                session: SessionId(1),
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
            cwd: folder.into(),
        });
        pane
    }
}

/// Where the code of a diff line starts: the left edge of the widest block that wrapped on to further lines.
fn wrapped_code_left(text: &str) -> f32 {
    use iced::advanced::layout::{Limits, Node};
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::Tree;

    fn find(node: &Node, x: f32, out: &mut Vec<(f32, f32)>) {
        let x = x + node.bounds().x;
        if node.children().is_empty() && node.size().height > 30.0 {
            out.push((node.size().width, x));
        }
        for child in node.children() {
            find(child, x, out);
        }
    }

    for font in dawsha_desktop::ui::fonts::FILES {
        iced::advanced::graphics::text::font_system()
            .write()
            .expect("fonts")
            .load_font(std::borrow::Cow::Borrowed(*font));
    }
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        dawsha_desktop::ui::fonts::ui(),
        iced::Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("a software renderer");
    let settings = Settings::default();
    let look = dawsha_desktop::ui::Look::new(dawsha_desktop::theme::palette(
        settings.theme,
        settings.accent,
    ));
    let code = dawsha_desktop::ui::Code {
        text,
        mark: dawsha_desktop::ui::DiffMark::Same,
        spans: &[],
        changed: None,
    };
    let mut element: iced::Element<'_, ()> =
        dawsha_desktop::ui::diff_line(&look, code, Some(1), Some(1), None);
    let mut tree = Tree::new(&element);
    let limits = Limits::new(iced::Size::ZERO, iced::Size::new(340.0, 1000.0));
    let node = element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &limits);
    let mut found = Vec::new();
    find(&node, 0.0, &mut found);
    found
        .into_iter()
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .expect("a wrapped block")
        .1
}

#[test]
fn a_wrapped_line_carries_on_under_its_code() {
    let words = "let total = sum(request.lines) + tax(request.lines) + shipping(request)";
    let flat = wrapped_code_left(words);
    let indented = wrapped_code_left(&format!("        {words}"));
    assert!(
        (indented - flat - 8.0 * 7.5).abs() < 2.0,
        "{flat} then {indented}"
    );
}

/// Every leaf of `element` laid out in `size`: where it is and how big.
fn leaves<M>(mut element: iced::Element<'_, M>, size: iced::Size) -> Vec<iced::Rectangle> {
    use iced::advanced::layout::{Limits, Node};
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::Tree;

    fn walk(node: &Node, x: f32, y: f32, out: &mut Vec<iced::Rectangle>) {
        let at = node.bounds();
        let (x, y) = (x + at.x, y + at.y);
        if node.children().is_empty() {
            out.push(iced::Rectangle::new(iced::Point::new(x, y), at.size()));
        }
        for child in node.children() {
            walk(child, x, y, out);
        }
    }

    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        dawsha_desktop::ui::fonts::ui(),
        iced::Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("a software renderer");
    let mut tree = Tree::new(&element);
    let node =
        element
            .as_widget_mut()
            .layout(&mut tree, &renderer, &Limits::new(iced::Size::ZERO, size));
    let mut out = Vec::new();
    walk(&node, 0.0, 0.0, &mut out);
    out
}

#[test]
fn an_open_board_row_has_its_detail_under_its_title() {
    let settings = Settings::default();
    let look = dawsha_desktop::ui::Look::new(dawsha_desktop::theme::palette(
        settings.theme,
        settings.accent,
    ));
    let detail: iced::Element<'_, ()> = dawsha_desktop::ui::board_detail(
        &look,
        iced::widget::Space::new().width(10.0).height(10.0),
    );
    let at = leaves(detail, iced::Size::new(600.0, 200.0))[0].x;
    // The row's padding, its 24 px avatar and the gap after it.
    assert!((at - 48.0).abs() < 0.5, "{at}");
}

#[test]
fn the_back_button_stays_put_while_the_page_loads() {
    let mut app = App::new(None, String::new(), Settings::default());
    let settings = Settings::default();
    let palette = dawsha_desktop::theme::palette(settings.theme, settings.accent);
    let chevron = |app: &App| {
        let page = dawsha_desktop::view::delivery::delivery_view(
            &app.delivery,
            "C:\\repo",
            palette,
            false,
        );
        leaves(page, iced::Size::new(1100.0, 700.0))
            .into_iter()
            .filter(|leaf| leaf.width == leaf.height && (10.0..=16.0).contains(&leaf.width))
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .expect("the chevron")
            .x
    };
    app.delivery.detail = Some(DetailPane::loading(
        "C:\\repo",
        42,
        Some(ProviderKind::Github),
    ));
    let loading = chevron(&app);
    app.delivery.detail = open_review().delivery.detail;
    let loaded = chevron(&app);
    assert!((loading - loaded).abs() < 0.5, "{loading} then {loaded}");
}

#[test]
fn the_board_search_is_not_squashed_without_a_project_picker() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.companion = false;
    app.layout = Layout::TeamBoard;
    app.window = iced::Size::new(1000.0, 800.0);
    app.team_board.tab = BoardTab::Items;
    app.team_board.data = Some(TeamBoardData::default());
    let page = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    let widest = leaves(page, app.window)
        .into_iter()
        .filter(|leaf| leaf.x > 280.0 && (100.0..200.0).contains(&leaf.y) && leaf.height <= 30.0)
        .map(|leaf| leaf.width)
        .fold(0.0, f32::max);
    assert!(widest > 300.0, "{widest}");
}
