//! Bottom panel tabs, resizing, limits and remembered state are reachable in the window.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::FilesMsg;
use dawsha_desktop::settings::{self, Settings};
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Point, Size};

fn layout(app: &App) -> Node {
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
        &Limits::new(Size::ZERO, Size::new(1280.0, 800.0)),
    )
}

fn contains_height(node: &Node, height: f32) -> bool {
    (node.size().height - height).abs() < 0.5
        || node
            .children()
            .iter()
            .any(|child| contains_height(child, height))
}

fn send(app: &mut App, message: Msg) {
    drop(app::update(app, message));
}

#[test]
fn panel_resize_is_visible_and_remembered_in_settings() {
    let settings_folder =
        std::env::temp_dir().join(format!("dawsha-files-panel-window-{}", std::process::id()));
    std::fs::create_dir_all(&settings_folder).expect("create isolated settings folder");
    let settings_file = settings_folder.join("settings.json");
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.settings_file = Some(settings_file.clone());
    app.files.bottom_panel_open = true;
    app.files.bottom_panel_height = 220.0;
    app.cursor_position = Point::new(400.0, 400.0);

    send(&mut app, Msg::Files(FilesMsg::BottomPanelResizeStart));
    send(&mut app, Msg::CursorMoved(Point::new(400.0, 250.0)));
    send(&mut app, Msg::Files(FilesMsg::BottomPanelResizeEnd));

    assert_eq!(app.files.bottom_panel_height, 370.0);
    assert!(contains_height(&layout(&app), 370.0));
    let saved = std::fs::read_to_string(&settings_file).expect("read isolated settings file");
    let (restored, warnings) = settings::parse(&saved);
    assert!(warnings.is_empty());
    assert_eq!(restored.files_panel_height, 370.0);
    assert!(restored.files_panel_open);
    let restored_app = App::new(None, String::new(), restored);
    assert_eq!(restored_app.files.bottom_panel_height, 370.0);
    assert!(restored_app.files.bottom_panel_open);
    std::fs::remove_dir_all(settings_folder).expect("remove isolated settings folder");
}

#[test]
fn panel_resize_clamps_to_electron_minimum_and_window_fraction() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.bottom_panel_open = true;
    app.files.bottom_panel_height = 220.0;
    app.cursor_position = Point::new(400.0, 400.0);
    send(&mut app, Msg::Files(FilesMsg::BottomPanelResizeStart));
    send(&mut app, Msg::CursorMoved(Point::new(400.0, -200.0)));
    assert_eq!(app.files.bottom_panel_height, 560.0);
    send(&mut app, Msg::CursorMoved(Point::new(400.0, 800.0)));
    assert_eq!(app.files.bottom_panel_height, 160.0);
}

#[test]
fn panel_is_closed_by_default() {
    let app = App::new(None, String::new(), Settings::default());
    assert!(!app.files.bottom_panel_open);
    assert_eq!(app.files.bottom_panel_height, 220.0);
}
