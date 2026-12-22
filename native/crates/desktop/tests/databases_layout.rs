//! Headless layout checks for the Services Databases page across widths, themes and states.

use dawsha_desktop::app::{App, DbDocument, Layout};
use dawsha_desktop::services_ui::Page;
use dawsha_desktop::settings::{Settings, Theme};
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};
use serde_json::json;

fn app(theme: Theme, filled: bool, table: bool, dialog: bool) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.settings.theme = theme;
    app.layout = Layout::Databases;
    app.services.page = Page::Databases;
    app.db.connection_dialog_open = dialog;
    if filled {
        app.db.connections = vec![json!({
            "id": "db-test",
            "name": "Local Arabic متجر",
            "engine": "postgres",
            "database": "inventory"
        })];
        app.db.selected = "db-test".into();
        app.db.database = "inventory".into();
        app.db.tables = vec![
            dawsha_db::types::DbTable {
                name: "orders".into(),
                kind: "BASE TABLE".into(),
            },
            dawsha_db::types::DbTable {
                name: "products".into(),
                kind: "BASE TABLE".into(),
            },
        ];
        app.db.open_tables = vec!["orders".into()];
        app.db.table = "orders".into();
        app.db.active_document = if table {
            DbDocument::Table
        } else {
            DbDocument::Query
        };
        app.db.result = Some(dawsha_db::types::QueryResult {
            columns: vec!["item".into(), "count".into(), "note".into()],
            rows: vec![vec![
                json!("منتج عربي طويل للتأكد من القص دون فقد النص"),
                json!(12),
                serde_json::Value::Null,
            ]],
            row_count: 1,
            truncated: false,
            ms: 2,
            affected: None,
        });
    }
    if dialog {
        app.db.engine = "sqlite".into();
        app.db.file = r"C:\Data\متجر.sqlite".into();
    }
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
        &Limits::new(Size::ZERO, Size::new(width, 820.0)),
    )
}

fn children_fit(node: &Node) -> bool {
    node.children().iter().all(|child| {
        // A child wider than its parent is the database grid's horizontal scroll content.
        child.size().width > node.size().width + 0.5
            || child.size().height > node.size().height + 0.5
            || (child.bounds().x >= -0.5
                && child.bounds().x + child.size().width <= node.size().width + 0.5
                && child.bounds().y >= -0.5
                && child.bounds().y + child.size().height <= node.size().height + 0.5
                && children_fit(child))
    })
}

fn overflow(node: &Node, path: String) -> Option<String> {
    node.children()
        .iter()
        .enumerate()
        .find_map(|(index, child)| {
            let child_path = format!("{path}/{index}");
            if child.bounds().x < -0.5
                || child.bounds().x + child.size().width > node.size().width + 0.5
                || child.bounds().y < -0.5
                || child.bounds().y + child.size().height > node.size().height + 0.5
            {
                Some(format!(
                    "{child_path}: x/y {}, {}, size {}, {}, parent {}, {}",
                    child.bounds().x,
                    child.bounds().y,
                    child.size().width,
                    child.size().height,
                    node.size().width,
                    node.size().height
                ))
            } else {
                overflow(child, child_path)
            }
        })
}

#[test]
fn databases_services_layout_fits_empty_and_filled_states_in_both_themes() {
    for theme in [Theme::GridDark, Theme::GithubLight] {
        for filled in [false, true] {
            for table in [false, true] {
                for dialog in [false, true] {
                    let app = app(theme, filled, table, dialog);
                    for width in [1000.0, 1280.0, 1600.0] {
                        let node = layout(&app, width);
                        assert!(children_fit(&node), "database controls are clipped at {width}px, theme {theme:?}, filled {filled}, table {table}, dialog {dialog}: {:?}", overflow(&node, "root".into()));
                    }
                }
            }
        }
    }
}
