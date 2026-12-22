//! Outline symbols from the language service are shown and stale answers are ignored.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesMsg, OpenTab, OutlineSymbol, TabBody};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};
use serde_json::json;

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

fn count_nodes(node: &Node) -> usize {
    1 + node.children().iter().map(count_nodes).sum::<usize>()
}

fn send(app: &mut App, message: Msg) {
    drop(app::update(app, message));
}

#[test]
fn language_symbols_render_in_outline_and_old_answers_are_ignored() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.folder = Some(r"C:\Users\test\مشروع".to_string());
    app.files.tabs.push(OpenTab {
        path: "src/ملف.ts".to_string(),
        body: TabBody::Loading,
        line: None,
        column: None,
    });
    app.files.active = Some(0);
    app.files.outline_request = Some(("src/ملف.ts".to_string(), 8));
    app.files.outline_request_number = 8;
    let folded_view = layout(&app);
    let folded_nodes = count_nodes(&folded_view);

    send(
        &mut app,
        Msg::Files(FilesMsg::OutlineLoaded(
            "src/old.ts".to_string(),
            7,
            Ok(vec![OutlineSymbol {
                name: "stale".to_string(),
                kind: "function".to_string(),
                line: 1,
                depth: 0,
            }]),
        )),
    );
    assert!(app.files.outline_symbols.is_empty());

    send(
        &mut app,
        Msg::Files(FilesMsg::OutlineLoaded(
            "src/ملف.ts".to_string(),
            8,
            Ok(vec![OutlineSymbol {
                name: "دالة_مرحبا".to_string(),
                kind: "function".to_string(),
                line: 12,
                depth: 0,
            }]),
        )),
    );
    assert_eq!(app.files.outline_symbols[0].name, "دالة_مرحبا");
    assert!(count_nodes(&layout(&app)) > folded_nodes);
}

#[test]
fn document_symbol_shapes_keep_nested_and_flat_results() {
    let symbols = dawsha_desktop::app::files::nav::parse_outline_symbols(&json!([
        {
            "name": "النوع",
            "kind": 5,
            "range": {"start": {"line": 2}},
            "children": [{
                "name": "تشغيل",
                "kind": 6,
                "range": {"start": {"line": 8}}
            }]
        },
        {
            "name": "open_file",
            "kind": 12,
            "location": {"range": {"start": {"line": 21}}}
        }
    ]));
    assert_eq!(symbols.len(), 3);
    assert_eq!(symbols[0].name, "النوع");
    assert_eq!(symbols[1].depth, 1);
    assert_eq!(symbols[1].line, 9);
    assert_eq!(symbols[2].line, 22);
}
