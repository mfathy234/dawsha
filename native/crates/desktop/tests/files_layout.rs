//! The Files layout fits its target widths, themes, Arabic names and open states.

use dawsha_desktop::app::{App, Layout, Msg};
use dawsha_desktop::files_ui::{OpenSessionFile, OpenTab, TabBody};
use dawsha_desktop::settings::{Settings, Theme};
use dawsha_desktop::view::view;
use dawsha_git::{GitFileEntry, GitStatusInfo, RepoStatus};
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

fn layout(app: &App, width: f32) -> Node {
    let mut element = view(app, window::Id::unique());
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer is available");
    let mut tree = Tree::new(&element);
    element.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &Limits::new(Size::ZERO, Size::new(width, 800.0)),
    )
}

fn descendants(node: &Node, found: &mut Vec<(f32, f32)>) {
    found.push((node.size().width, node.size().height));
    for child in node.children() {
        descendants(child, found);
    }
}

fn absolute_bounds(node: &Node, parent_x: f32, parent_y: f32, found: &mut Vec<iced::Rectangle>) {
    let local = node.bounds();
    let absolute = iced::Rectangle {
        x: parent_x + local.x,
        y: parent_y + local.y,
        ..local
    };
    found.push(absolute);
    for child in node.children() {
        absolute_bounds(child, absolute.x, absolute.y, found);
    }
}

fn centered_empty_state(node: &Node) -> bool {
    let Some(content) = node.children().first() else {
        return false;
    };
    let parent = node.bounds();
    let child = content.bounds();
    let is_editor_fill = parent.width >= 350.0 && parent.height >= 400.0;
    let is_empty_content = content.size().height >= 100.0 && content.size().height <= 300.0;
    is_editor_fill
        && is_empty_content
        && (child.y - (parent.height - child.height) / 2.0).abs() <= 8.0
        || node.children().iter().any(centered_empty_state)
}

fn has_stacked_action_rows(node: &Node) -> bool {
    if node.children().len() == 2 {
        let first = node.children()[0].bounds();
        let second = node.children()[1].bounds();
        let centers_align =
            (first.x + first.width / 2.0 - second.x - second.width / 2.0).abs() < 8.0;
        if centers_align && second.y >= first.y + first.height {
            return true;
        }
    }
    node.children().iter().any(has_stacked_action_rows)
}

fn children_fit(node: &Node) -> bool {
    node.children().iter().all(|child| {
        child.bounds().x >= -0.5
            && child.bounds().y >= -0.5
            && child.bounds().x + child.size().width <= node.size().width + 0.5
            && child.bounds().y + child.size().height <= node.size().height + 0.5
            && children_fit(child)
    })
}

fn app(theme: Theme, open_file: bool, width: f32) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.settings.theme = theme;
    app.window = Size::new(width, 800.0);
    app.files.folder = Some(r"C:\Users\test\مشروع طويل".to_string());
    app.files.listing = Some(dawsha_files::ExplorerListing {
        files: vec!["src/ملف-عربي-طويل-جداً.ts".to_string()],
        truncated: false,
        repo: false,
        prefix: String::new(),
        ignored: Vec::new(),
        ignored_more: 0,
    });
    if open_file {
        app.files.tabs.push(OpenTab {
            path: "src/ملف-عربي-طويل-جداً.ts".to_string(),
            body: TabBody::Loading,
            line: None,
            column: None,
        });
        app.files.active = Some(0);
    }
    app
}

#[test]
fn files_regions_fit_at_target_widths_in_both_themes_and_open_states() {
    for theme in [Theme::GridDark, Theme::GithubLight] {
        for open_file in [false, true] {
            for width in [1000.0, 1280.0, 1600.0] {
                let app = app(theme, open_file, width);
                let node = layout(&app, width);
                assert!(
                    children_fit(&node),
                    "Files content clips at {width}px, {theme:?}, open={open_file}"
                );
                if !open_file {
                    assert!(
                        centered_empty_state(&node),
                        "The empty state is not centered within 8px at {width}px, {theme:?}"
                    );
                    assert!(
                        has_stacked_action_rows(&node),
                        "The empty state actions are not shown as two rows"
                    );
                }
                let mut geometry = Vec::new();
                absolute_bounds(&node, 0.0, 0.0, &mut geometry);
                let rail = geometry
                    .iter()
                    .find(|area| (area.width - 46.0).abs() < 0.5 && area.height >= 709.0)
                    .expect(
                        "the 46px activity rail spans the full Files viewport below the run bar",
                    );
                let explorer = geometry
                    .iter()
                    .find(|area| {
                        area.x >= rail.x + 45.5
                            && area.width >= 200.0
                            && area.width <= 560.0
                            && area.height >= 709.0
                    })
                    .expect("the explorer is beside the full-height activity rail");
                assert!(explorer.x >= rail.x + rail.width - 0.5);
                let first_rail_button = geometry
                    .iter()
                    .filter(|area| {
                        (area.width - 36.0).abs() < 0.5
                            && (area.height - 36.0).abs() < 0.5
                            && area.x >= rail.x
                            && area.x + area.width <= rail.x + rail.width
                    })
                    .min_by(|left, right| left.y.total_cmp(&right.y))
                    .expect("the rail has a 36px first icon button");
                assert!(
                    (first_rail_button.y - rail.y - dawsha_desktop::ui::tokens::SP2).abs() < 0.5,
                    "The first rail icon has Electron's top padding at {width}px"
                );
                assert!(
                    (first_rail_button.x + first_rail_button.width / 2.0
                        - (rail.x + rail.width / 2.0))
                        .abs()
                        < 0.5,
                    "The first rail icon is centred at {width}px: rail={rail:?}, icon={first_rail_button:?}"
                );
                let mut sizes = Vec::new();
                descendants(&node, &mut sizes);
                assert!(
                    sizes.iter().any(|(w, _)| (*w - 46.0).abs() < 0.5),
                    "The activity rail is missing at {width}px"
                );
                assert!(
                    sizes.iter().any(|(w, _)| {
                        let expected = if width <= 1100.0 { 220.0 } else { 260.0 };
                        (*w - expected).abs() < 0.5
                    }),
                    "The inspector is missing at {width}px"
                );
                assert!(
                    sizes.iter().any(|(w, h)| *w >= 300.0 && *h >= 480.0),
                    "The editor does not retain 60% of the window height at {width}px"
                );
            }
        }
    }
}

#[test]
fn compact_tree_rows_are_28_pixels_high_with_arabic_names() {
    let app = App::new(None, String::new(), Settings::default());
    let look = dawsha_desktop::ui::Look::new(dawsha_desktop::theme::palette(
        Theme::GridDark,
        app.settings.accent,
    ));
    let mut element: iced::Element<'_, Msg> =
        dawsha_desktop::ui::list_row(&look, "ملف عربي طويل جداً.ts")
            .compact()
            .into();
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer is available");
    let mut tree = Tree::new(&element);
    let node = element.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &Limits::new(Size::ZERO, Size::new(280.0, 40.0)),
    );
    assert_eq!(node.size().height, 28.0);
    assert!(children_fit(&node));
}

#[test]
fn source_control_badge_is_present_when_git_reports_changed_files() {
    let mut app = app(Theme::GridDark, false, 1280.0);
    let without_changes = layout(&app, 1280.0);
    let mut before = Vec::new();
    descendants(&without_changes, &mut before);
    let before_nodes = before.len();

    app.files.scm.status = Some(RepoStatus {
        root: r"C:\Users\test\مشروع طويل".to_string(),
        info: GitStatusInfo {
            files: vec![changed_file("src/a.ts"), changed_file("src/b.ts")],
            ..GitStatusInfo::default()
        },
    });
    let with_changes = layout(&app, 1280.0);
    let mut after = Vec::new();
    descendants(&with_changes, &mut after);
    assert!(
        after.len() > before_nodes,
        "Source control count badge is missing"
    );
}

#[test]
fn explorer_sections_expand_with_their_file_rows() {
    let mut app = app(Theme::GridDark, false, 1280.0);
    let folded = layout(&app, 1280.0);
    let mut folded_sizes = Vec::new();
    descendants(&folded, &mut folded_sizes);

    app.files.changes_section_open = true;
    app.files.open_sessions_section_open = true;
    app.files.open_session_files = vec![OpenSessionFile {
        path: "src/ملف عربي.ts".to_string(),
        sessions: vec!["Codex 1".to_string()],
    }];
    app.files.scm.status = Some(RepoStatus {
        root: r"C:\Users\test\مشروع طويل".to_string(),
        info: GitStatusInfo {
            files: vec![changed_file("src/a.ts")],
            ..GitStatusInfo::default()
        },
    });
    let expanded = layout(&app, 1280.0);
    let mut expanded_sizes = Vec::new();
    descendants(&expanded, &mut expanded_sizes);
    assert!(expanded_sizes.len() > folded_sizes.len());
    assert!(children_fit(&expanded));
}

fn changed_file(path: &str) -> GitFileEntry {
    GitFileEntry {
        path: path.to_string(),
        orig_path: None,
        index: 'M',
        worktree: ' ',
        untracked: false,
        conflicted: false,
        added: None,
        removed: None,
    }
}
