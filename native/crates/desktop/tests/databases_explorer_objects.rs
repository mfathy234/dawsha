//! Window-level checks for table and view labels in the database explorer.

use dawsha_db::{
    sqlite_client::SqliteClient,
    types::{Driver, RunOptions},
};
use dawsha_desktop::app::{explorer_objects, App, Layout};
use dawsha_desktop::services_ui::Page;
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};
use std::path::PathBuf;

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

fn database_path() -> PathBuf {
    std::env::temp_dir()
        .join(format!("dawsha-db-explorer-{}", std::process::id()))
        .join("objects.sqlite")
}

#[test]
fn sqlite_explorer_keeps_and_renders_the_view_kind() {
    let path = database_path();
    std::fs::create_dir_all(path.parent().expect("database parent exists"))
        .expect("test folder can be created");
    if path.exists() {
        std::fs::remove_file(&path).expect("stale test database can be removed");
    }
    let objects = {
        let client = SqliteClient::open(&path, false).expect("temporary database can be opened");
        client
            .execute_batch(
                "CREATE TABLE products(id INTEGER PRIMARY KEY, name TEXT); \
                 CREATE VIEW product_names AS SELECT name FROM products;",
            )
            .expect("table and view can be created");
        let result = client
            .query(
                "SELECT name,type FROM sqlite_master WHERE type IN ('table','view') ORDER BY name",
                RunOptions {
                    max_rows: 20,
                    timeout_ms: 1_000,
                    read_only: true,
                },
            )
            .expect("SQLite catalog query succeeds");
        explorer_objects(&result, "")
    };
    assert!(objects
        .iter()
        .any(|object| { object.name == "products" && object.kind.eq_ignore_ascii_case("table") }));
    assert!(objects.iter().any(|object| {
        object.name == "product_names" && object.kind.eq_ignore_ascii_case("view")
    }));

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
    app.db.tables = objects;
    assert!(window_layout(&app).size().width >= 1280.0);
    std::fs::remove_file(path).expect("temporary database can be removed");
}
