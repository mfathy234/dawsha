//! Window-level checks for SQL Server catalog selection.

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

#[test]
fn catalog_picker_is_reachable_and_selection_resets_the_explorer() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.layout = Layout::Databases;
    app.services.page = Page::Databases;
    app.db.connections = vec![
        serde_json::json!({
            "id": "db-test",
            "name": "SQL Server",
            "engine": "sqlserver",
            "database": "Inventory"
        }),
        serde_json::json!({
            "id": "db-other",
            "name": "Local SQLite",
            "engine": "sqlite",
            "database": "local"
        }),
    ];
    app.db.selected = "db-test".into();
    app.db.database = "Inventory".into();
    app.db.selected_database = "Inventory".into();
    app.db.database_catalogs = vec!["Inventory".into(), "Archive".into()];
    app.db.catalog_menu_open = true;
    app.db.open_tables = vec!["orders".into()];
    app.db.table = "orders".into();
    assert!(window_layout(&app).size().width >= 1280.0);

    assert!(app.db.select_database("Archive"));
    assert_eq!(app.db.selected_database, "Archive");
    assert!(app.db.open_tables.is_empty());
    assert!(app.db.tables.is_empty());
    assert!(!app.db.catalog_menu_open);
    assert!(!app.db.select_database("outside the catalog list"));
    assert!(app.db.switch_connection("db-other"));
    assert_eq!(app.db.selected, "db-other");
    assert!(app.db.database_catalogs.is_empty());
    assert_eq!(app.db.query_tabs.len(), 1);
}
