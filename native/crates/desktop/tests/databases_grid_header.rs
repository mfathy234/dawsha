//! Window-level checks for the sticky header in the table document grid.

use dawsha_db::types::QueryResult;
use dawsha_desktop::app::{App, DbDocument, Layout};
use dawsha_desktop::services_ui::Page;
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

fn has_header_above_scroll(node: &Node) -> bool {
    node.children()
        .windows(2)
        .any(|pair| (pair[0].size().height - 34.0).abs() < 0.5 && pair[1].size().height > 100.0)
        || node.children().iter().any(has_header_above_scroll)
}

#[test]
fn table_grid_header_is_outside_the_vertical_rows_scroller() {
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
    app.db.active_document = DbDocument::Table;
    app.db.table = "items".into();
    app.db.result = Some(QueryResult {
        columns: vec!["id".into(), "name".into()],
        rows: (0..20)
            .map(|index| vec![index.into(), format!("row {index}").into()])
            .collect(),
        row_count: 20,
        truncated: false,
        ms: 1,
        affected: None,
    });

    let mut element = view(&app, window::Id::unique());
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
        &Limits::new(Size::ZERO, Size::new(1280.0, 820.0)),
    );
    assert!(has_header_above_scroll(&node));
}
