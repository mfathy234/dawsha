//! Files toolbar and path control positions match the Electron layout.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesMsg, OpenTab, TabBody};
use dawsha_desktop::settings::{Settings, Theme};
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

fn make_app(theme: Theme, width: f32) -> App {
    let settings = Settings {
        theme,
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    app.layout = Layout::Files;
    app.window.width = width;
    app
}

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

fn absolute_bounds(node: &Node, x: f32, y: f32, found: &mut Vec<iced::Rectangle>) {
    let local = node.bounds();
    let absolute = iced::Rectangle {
        x: x + local.x,
        y: y + local.y,
        ..local
    };
    found.push(absolute);
    for child in node.children() {
        absolute_bounds(child, absolute.x, absolute.y, found);
    }
}

fn fits(node: &Node) -> bool {
    node.children().iter().all(|child| {
        let bounds = child.bounds();
        bounds.x >= -0.5
            && bounds.y >= -0.5
            && bounds.x + bounds.width <= node.size().width + 0.5
            && bounds.y + bounds.height <= node.size().height + 0.5
            && fits(child)
    })
}

fn node_count(node: &Node) -> usize {
    1 + node.children().iter().map(node_count).sum::<usize>()
}

fn send(app: &mut App, message: Msg) {
    drop(app::update(app, message));
}

#[test]
fn run_picker_and_actions_share_one_vertical_center_at_target_widths() {
    for width in [1000.0, 1280.0, 1600.0] {
        let app = make_app(Theme::GridDark, width);
        let node = layout(&app, width);
        let mut geometry = Vec::new();
        absolute_bounds(&node, 0.0, 0.0, &mut geometry);
        let bar = geometry
            .iter()
            .find(|area| (area.width - width).abs() < 0.5 && (area.height - 42.0).abs() < 0.5)
            .expect("run bar fills its row");
        let controls: Vec<_> = geometry
            .iter()
            .filter(|area| {
                (area.height - 32.0).abs() < 0.5
                    && area.x >= bar.x
                    && area.x + area.width <= bar.x + bar.width
                    && area.y >= bar.y
                    && area.y + area.height <= bar.y + bar.height
            })
            .collect();
        assert!(controls.len() >= 4);
        assert!(controls
            .iter()
            .all(|area| { (area.y + area.height / 2.0 - (bar.y + bar.height / 2.0)).abs() < 0.5 }));

        let mut picker_app = make_app(Theme::GridDark, width);
        picker_app.files.debug.picker_open = true;
        let picker = layout(&picker_app, width);
        assert!(fits(&picker));
        assert!(node_count(&picker) > node_count(&node));
    }
}

#[test]
fn status_encoding_control_is_centred_in_its_27_pixel_row() {
    let mut app = make_app(Theme::GridDark, 1280.0);
    app.files.folder = Some(r"C:\projects\demo-shop".into());
    let node = layout(&app, 1280.0);
    let mut geometry = Vec::new();
    absolute_bounds(&node, 0.0, 0.0, &mut geometry);
    let status = geometry
        .iter()
        .find(|area| area.height >= 27.0 && area.height < 30.0 && area.width > 500.0)
        .expect("status bar has a 27 pixel row");
    let encoding = geometry
        .iter()
        .find(|area| {
            (area.height - 24.0).abs() < 0.5
                && area.x >= status.x
                && area.x + area.width <= status.x + status.width
                && area.y >= status.y
                && area.y + area.height <= status.y + status.height
        })
        .expect("encoding is inside the status row");
    assert!((encoding.y + 12.0 - (status.y + 13.5)).abs() < 0.5);
    let status_text: Vec<_> = geometry
        .iter()
        .filter(|area| {
            (area.height - 20.0).abs() < 0.5
                && area.x >= status.x
                && area.x + area.width <= status.x + status.width
                && area.y >= status.y
                && area.y + area.height <= status.y + status.height
        })
        .collect();
    assert!(
        !status_text.is_empty(),
        "plain project name is in the status row"
    );
    assert!(status_text.iter().all(|area| {
        (area.y + area.height / 2.0 - (status.y + status.height / 2.0)).abs() < 0.5
    }));
}

#[test]
fn bottom_and_inspector_tabs_share_their_header_baselines() {
    let app = make_app(Theme::GridDark, 1280.0);
    let node = layout(&app, 1280.0);
    let mut geometry = Vec::new();
    absolute_bounds(&node, 0.0, 0.0, &mut geometry);

    let bottom = geometry
        .iter()
        .find(|area| area.width > 900.0 && (area.height - 36.0).abs() < 0.5)
        .expect("bottom panel has its 36 pixel tab row");
    let bottom_tabs: Vec<_> = geometry
        .iter()
        .filter(|area| {
            (area.height - 36.0).abs() < 0.5
                && area.width < 300.0
                && area.x >= bottom.x
                && area.x + area.width <= bottom.x + bottom.width
                && area.y >= bottom.y
                && area.y + area.height <= bottom.y + bottom.height
        })
        .collect();
    assert!(bottom_tabs.len() >= 4);
    assert!(bottom_tabs.iter().all(|area| {
        (area.y + area.height / 2.0 - (bottom.y + bottom.height / 2.0)).abs() < 0.5
    }));

    let inspector = geometry
        .iter()
        .find(|area| area.width >= 220.0 && area.width <= 280.0 && (area.height - 38.0).abs() < 0.5)
        .expect("inspector has its 38 pixel tab row");
    let mut inspector_tabs: Vec<_> = geometry
        .iter()
        .filter(|area| {
            area.width > 90.0
                && area.width < 130.0
                && (area.height - 36.0).abs() < 0.5
                && area.x >= inspector.x
                && area.x + area.width <= inspector.x + inspector.width
                && area.y >= inspector.y
                && area.y + area.height <= inspector.y + inspector.height
        })
        .collect();
    // A tab's button and its face share one rectangle.
    inspector_tabs.dedup_by(|a, b| (a.x - b.x).abs() < 0.5);
    assert_eq!(
        inspector_tabs.len(),
        2,
        "inspector tabs share the header width"
    );
    assert!((inspector_tabs[0].width - inspector_tabs[1].width).abs() < 0.5);
    let controls: Vec<_> = geometry
        .iter()
        .filter(|area| {
            (area.width - 24.0).abs() < 0.5
                && (area.height - 24.0).abs() < 0.5
                && area.x >= inspector.x
                && area.x + area.width <= inspector.x + inspector.width
                && area.y >= inspector.y
                && area.y + area.height <= inspector.y + inspector.height
        })
        .collect();
    assert!(
        controls.len() >= 2,
        "refresh and hide controls are beside the tabs"
    );
    assert!(controls.iter().all(|area| {
        (area.y + area.height / 2.0 - (inspector.y + inspector.height / 2.0)).abs() < 0.5
    }));
    let rightmost = controls
        .iter()
        .max_by(|left, right| left.x.total_cmp(&right.x))
        .expect("inspector hide button is present");
    assert!(rightmost.x > inspector.x + inspector.width - 50.0);
}

#[test]
fn status_toast_has_the_same_bottom_inset_as_electron() {
    let mut app = make_app(Theme::GridDark, 1280.0);
    app.status = "A status toast for layout measurement.".into();
    let node = layout(&app, 1280.0);
    let mut geometry = Vec::new();
    absolute_bounds(&node, 0.0, 0.0, &mut geometry);
    assert!(geometry.iter().any(|area| {
        area.x > 800.0
            && area.width <= 380.5
            && area.width > 250.0
            && (800.0 - 16.0 - (area.y + area.height)).abs() < 0.5
    }));
}

#[test]
fn path_bar_and_explorer_controls_fit_at_target_widths() {
    for width in [1000.0, 1280.0, 1600.0] {
        let mut app = make_app(Theme::GridDark, width);
        app.files.tabs.push(OpenTab {
            path: "src/cart.ts".into(),
            body: TabBody::Loading,
            line: None,
            column: None,
        });
        app.files.active = Some(0);
        app.files
            .nav_history
            .record(dawsha_desktop::app::files::nav_history::Point::new(
                "src/other.ts",
                0,
            ));
        let node = layout(&app, width);
        assert!(fits(&node), "path bar clips at {width}px");
        let mut geometry = Vec::new();
        absolute_bounds(&node, 0.0, 0.0, &mut geometry);
        assert!(geometry
            .iter()
            .any(|area| area.width > 450.0 && (area.height - 40.0).abs() < 0.5));
    }

    let app = make_app(Theme::GridDark, 1280.0);
    let node = layout(&app, 1280.0);
    let mut geometry = Vec::new();
    absolute_bounds(&node, 0.0, 0.0, &mut geometry);
    let explorer = geometry
        .iter()
        .find(|area| (area.width - 280.0).abs() < 0.5 && area.height > 700.0)
        .expect("explorer has its saved column width");
    let controls: Vec<_> = geometry
        .iter()
        .filter(|area| (area.width - (explorer.width - 24.0)).abs() < 0.5)
        .collect();
    assert!(controls.len() >= 2);
    assert!(controls.iter().all(|area| {
        (area.x - explorer.x - 12.0).abs() < 0.5
            && area.x + area.width <= explorer.x + explorer.width - 11.5
    }));
}

#[test]
fn path_bar_changes_view_and_opens_native_history_actions() {
    let mut app = make_app(Theme::GridDark, 1280.0);
    app.files.tabs.push(OpenTab {
        path: "src/cart.ts".into(),
        body: TabBody::Loading,
        line: None,
        column: None,
    });
    app.files.active = Some(0);
    app.files
        .nav_history
        .record(dawsha_desktop::app::files::nav_history::Point::new(
            "src/previous.ts",
            0,
        ));
    app.files
        .outline_symbols
        .push(dawsha_desktop::files_ui::OutlineSymbol {
            name: "cartTotal".into(),
            kind: "function".into(),
            line: 1,
            depth: 0,
        });
    let before = node_count(&layout(&app, 1280.0));
    send(&mut app, Msg::Files(FilesMsg::PathMenuToggle));
    assert!(app.files.path_menu_open);
    assert!(node_count(&layout(&app, 1280.0)) > before);
    send(
        &mut app,
        Msg::Files(FilesMsg::SetMode(
            dawsha_desktop::files_ui::FilesMode::SourceControl,
        )),
    );
    assert_eq!(
        app.files.mode,
        dawsha_desktop::files_ui::FilesMode::SourceControl
    );
    send(
        &mut app,
        Msg::Files(FilesMsg::SetMode(
            dawsha_desktop::files_ui::FilesMode::Explorer,
        )),
    );
    assert_eq!(
        app.files.mode,
        dawsha_desktop::files_ui::FilesMode::Explorer
    );
    assert!(node_count(&layout(&app, 1280.0)) > 0);
}

#[test]
fn activity_rail_buttons_are_centered_below_the_top_inset() {
    let app = make_app(Theme::GridDark, 1280.0);
    let node = layout(&app, 1280.0);
    let mut geometry = Vec::new();
    absolute_bounds(&node, 0.0, 0.0, &mut geometry);
    let rail = geometry
        .iter()
        .find(|area| (area.width - 46.0).abs() < 0.5 && area.height > 700.0)
        .expect("Files rail occupies 46 pixels");
    let buttons: Vec<_> = geometry
        .iter()
        .filter(|area| {
            (area.width - 36.0).abs() < 0.5
                && (area.height - 36.0).abs() < 0.5
                && area.x >= rail.x
                && area.x + area.width <= rail.x + rail.width
                && area.y >= rail.y
                && area.y + area.height <= rail.y + rail.height
        })
        .collect();
    assert_eq!(
        buttons.len(),
        14,
        "seven rail controls each expose their button face"
    );
    assert!(buttons
        .iter()
        .all(|area| (area.x + area.width / 2.0 - (rail.x + rail.width / 2.0)).abs() < 0.5));
    let first = buttons
        .iter()
        .min_by(|left, right| left.y.total_cmp(&right.y))
        .expect("Explorer is the first rail action");
    assert!((first.y - rail.y - 8.0).abs() < 0.5);
}

#[test]
fn explorer_tree_and_section_headers_change_the_rendered_window() {
    let root = std::env::temp_dir().join(format!(
        "dawsha-files-explorer-window-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("src")).expect("temp project folder is available");
    std::fs::write(root.join("src").join("cart.ts"), "export const total = 42;")
        .expect("temp project file is writable");
    let folder = root.to_string_lossy().into_owned();
    let mut app = make_app(Theme::GridDark, 1280.0);
    app.settings.folder = Some(folder.clone());
    app.files.set_folder(Some(folder.clone()));
    app.files.listing = Some(dawsha_files::list_project(&folder, false).expect("project lists"));

    let closed_tree = layout(&app, 1280.0);
    let closed_count = node_count(&closed_tree);
    send(
        &mut app,
        Msg::Files(FilesMsg::ToggleFolder("src".to_string())),
    );
    assert!(node_count(&layout(&app, 1280.0)) > closed_count);

    send(&mut app, Msg::Files(FilesMsg::ToggleProjectSection));
    assert_eq!(app.files.project_section_open, Some(false));
    let folded_project = layout(&app, 1280.0);
    assert!(node_count(&folded_project) < closed_count);

    send(&mut app, Msg::Files(FilesMsg::ToggleChangesSection));
    send(&mut app, Msg::Files(FilesMsg::ToggleOpenSessionsSection));
    assert!(app.files.changes_section_open);
    assert!(app.files.open_sessions_section_open);
    assert!(node_count(&layout(&app, 1280.0)) > 0);
    std::fs::remove_dir_all(root).expect("temp project folder can be removed");
}
