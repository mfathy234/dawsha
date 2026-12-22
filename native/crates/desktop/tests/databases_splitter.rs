//! Window-level checks for the database query editor and results splitter.

use dawsha_desktop::app::{App, Layout};
use dawsha_desktop::services_ui::Page;
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

fn window_layout(app: &App) -> Node {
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
        &Limits::new(Size::ZERO, Size::new(1280.0, 820.0)),
    )
}

fn has_height(node: &Node, height: f32) -> bool {
    (node.size().height - height).abs() < 0.5
        || node
            .children()
            .iter()
            .any(|child| has_height(child, height))
}

#[test]
fn query_splitter_resizes_the_editor_inside_the_database_window() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.layout = Layout::Databases;
    app.services.page = Page::Databases;
    app.db.connections = vec![serde_json::json!({
        "id": "db-test",
        "name": "Local SQLite",
        "engine": "sqlite",
        "database": "inventory"
    })];
    app.db.selected = "db-test".into();

    assert!(has_height(&window_layout(&app), 220.0));
    app.db.resize_query_editor(300.0);
    assert!(has_height(&window_layout(&app), 300.0));
    app.db.resize_query_editor(10.0);
    assert_eq!(app.db.query_editor_height, 90.0);
    app.db.resize_query_editor(900.0);
    assert_eq!(app.db.query_editor_height, 680.0);
}
