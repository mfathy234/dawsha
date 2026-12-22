//! Window-level checks for independent database query documents.

use dawsha_db::types::QueryResult;
use dawsha_desktop::app::{App, Layout};
use dawsha_desktop::services_ui::Page;
use dawsha_desktop::settings::{Settings, Theme};
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

fn query_result(value: &str) -> QueryResult {
    QueryResult {
        columns: vec!["value".into()],
        rows: vec![vec![serde_json::Value::String(value.into())]],
        row_count: 1,
        truncated: false,
        ms: 1,
        affected: None,
    }
}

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
fn query_documents_keep_independent_sql_and_results_in_the_window() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.settings.theme = Theme::GridDark;
    app.layout = Layout::Databases;
    app.services.page = Page::Databases;
    app.db.connections = vec![serde_json::json!({
        "id": "db-test",
        "name": "Arabic متجر",
        "engine": "sqlite",
        "database": "inventory"
    })];
    app.db.selected = "db-test".into();
    app.db.editor = iced::widget::text_editor::Content::with_text("select 'مرحبا'");
    app.db.result = Some(query_result("نتيجة أولى"));
    app.db.save_active_query();

    let second = app
        .db
        .new_query_tab()
        .expect("second query id is available");
    app.db.editor = iced::widget::text_editor::Content::with_text("select 2");
    app.db.result = Some(query_result("second result"));
    app.db.save_active_query();

    let layout = window_layout(&app);
    assert_eq!(app.db.query_tabs.len(), 2);
    assert!(layout.size().width >= 1280.0);
    assert!(app.db.select_query_tab(1));
    assert_eq!(app.db.editor.text(), "select 'مرحبا'");
    assert_eq!(
        app.db
            .result
            .as_ref()
            .and_then(|result| result.rows.first()),
        Some(&vec![serde_json::Value::String("نتيجة أولى".into())])
    );
    assert!(app.db.select_query_tab(second));
    assert_eq!(app.db.editor.text(), "select 2");
    assert_eq!(
        app.db
            .result
            .as_ref()
            .and_then(|result| result.rows.first()),
        Some(&vec![serde_json::Value::String("second result".into())])
    );
    assert!(app.db.close_query_tab(second));
    assert_eq!(app.db.active_query_id, 1);
    assert_eq!(app.db.editor.text(), "select 'مرحبا'");

    let third = app.db.new_query_tab().expect("third query id is available");
    app.db.active_document = dawsha_desktop::app::DbDocument::Table;
    assert!(app.db.close_query_tab(third));
    assert_eq!(
        app.db.active_document,
        dawsha_desktop::app::DbDocument::Table
    );
}
