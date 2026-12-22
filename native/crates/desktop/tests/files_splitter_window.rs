//! Explorer and inspector splitters respect Electron limits and restore saved widths.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesMsg, FilesSplitter};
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
    element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, app.window))
}

fn has_width(node: &Node, width: f32) -> bool {
    (node.size().width - width).abs() < 0.5
        || node.children().iter().any(|child| has_width(child, width))
}

fn five_pixel_strips_fit(node: &Node) -> bool {
    if (node.size().height - 5.0).abs() < 0.5
        && node.size().width > 500.0
        && node.children().iter().any(|child| {
            let bounds = child.bounds();
            bounds.y < -0.5 || bounds.y + bounds.height > 5.5
        })
    {
        return false;
    }
    node.children().iter().all(five_pixel_strips_fit)
}

fn send(app: &mut App, message: Msg) {
    drop(app::update(app, message));
}

#[test]
fn column_splitters_resize_with_electron_limits_and_restore_saved_widths() {
    let folder = std::env::temp_dir().join(format!(
        "dawsha-files-splitter-window-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&folder).expect("create isolated settings folder");
    let settings_file = folder.join("settings.json");
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.settings_file = Some(settings_file.clone());
    app.cursor_position = Point::new(400.0, 300.0);

    send(
        &mut app,
        Msg::Files(FilesMsg::ColumnResizeStart(FilesSplitter::Explorer)),
    );
    send(&mut app, Msg::CursorMoved(Point::new(450.0, 300.0)));
    send(&mut app, Msg::Files(FilesMsg::ColumnResizeEnd));
    assert_eq!(app.files.explorer_width, 330.0);

    app.cursor_position = Point::new(900.0, 300.0);
    send(
        &mut app,
        Msg::Files(FilesMsg::ColumnResizeStart(FilesSplitter::Inspector)),
    );
    send(&mut app, Msg::CursorMoved(Point::new(850.0, 300.0)));
    send(&mut app, Msg::Files(FilesMsg::ColumnResizeEnd));
    assert_eq!(app.files.inspector_width, 310.0);
    let wide = layout(&app);
    assert!(has_width(&wide, 330.0));
    assert!(has_width(&wide, 310.0));

    app.window.width = 1000.0;
    let narrow = layout(&app);
    assert!(has_width(&narrow, 226.0));
    assert!(has_width(&narrow, 220.0));

    let saved = std::fs::read_to_string(&settings_file).expect("read isolated settings file");
    let (restored, warnings) = settings::parse(&saved);
    assert!(warnings.is_empty());
    let restored_app = App::new(None, String::new(), restored);
    assert_eq!(restored_app.files.explorer_width, 330.0);
    assert_eq!(restored_app.files.inspector_width, 310.0);
    std::fs::remove_dir_all(folder).expect("remove isolated settings folder");
}

#[test]
fn column_splitters_clamp_to_minimum_and_maximum_widths() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.cursor_position = Point::new(300.0, 200.0);
    send(
        &mut app,
        Msg::Files(FilesMsg::ColumnResizeStart(FilesSplitter::Explorer)),
    );
    send(&mut app, Msg::CursorMoved(Point::new(900.0, 200.0)));
    assert!(app.files.explorer_width <= 560.0);
    send(&mut app, Msg::CursorMoved(Point::new(-500.0, 200.0)));
    assert_eq!(app.files.explorer_width, 200.0);
}

#[test]
fn resize_stops_on_window_release_and_when_focus_or_layout_changes() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    send(
        &mut app,
        Msg::Files(FilesMsg::ColumnResizeStart(FilesSplitter::Explorer)),
    );
    send(&mut app, Msg::Files(FilesMsg::BottomPanelResizeStart));
    send(&mut app, Msg::Files(FilesMsg::DragEnd));
    assert!(app.files.column_drag_start.is_none());
    assert!(app.files.bottom_panel_drag_start.is_none());

    send(
        &mut app,
        Msg::Files(FilesMsg::ColumnResizeStart(FilesSplitter::Explorer)),
    );
    send(&mut app, Msg::WindowFocus(false));
    assert!(app.files.column_drag_start.is_none());

    send(
        &mut app,
        Msg::Files(FilesMsg::ColumnResizeStart(FilesSplitter::Explorer)),
    );
    send(&mut app, Msg::SetLayout(Layout::Grid));
    assert!(app.files.column_drag_start.is_none());
}

#[test]
fn horizontal_splitter_content_stays_inside_its_five_pixel_hit_strip() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.bottom_panel_open = true;
    let node = layout(&app);
    assert!(five_pixel_strips_fit(&node));
}
