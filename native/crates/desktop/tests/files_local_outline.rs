//! The outline read from the text itself, and how a server's answer takes its place.

use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesMsg, OpenTab, OutlineSymbol, TabBody};
use dawsha_desktop::outline::local_outline;
use dawsha_desktop::settings::Settings;

fn rows(path: &str, text: &str) -> Vec<(String, String, usize, usize)> {
    local_outline(path, text)
        .into_iter()
        .map(|symbol| (symbol.name, symbol.kind, symbol.line, symbol.depth))
        .collect()
}

fn row(name: &str, kind: &str, line: usize, depth: usize) -> (String, String, usize, usize) {
    (name.into(), kind.into(), line, depth)
}

#[test]
fn typescript_lists_top_level_declarations_and_class_members_only() {
    let text = "export interface LineItem { qty: number }\n\
        // function hidden() {}\n\
        export function lineTotal(item: LineItem) {\n  const inner = () => 1\n  if (item) { return '}' }\n}\n\
        export const sum = (items: number[]) => 0\n\
        export class Cart {\n  total(): number {\n    for (const a of []) {}\n    return 0\n  }\n}\n";
    assert_eq!(
        rows("src/totals.ts", text),
        vec![
            row("LineItem", "interface", 1, 0),
            row("lineTotal", "function", 3, 0),
            row("sum", "function", 7, 0),
            row("Cart", "class", 8, 0),
            row("total", "method", 9, 1),
        ]
    );
}

#[test]
fn csharp_python_and_markdown_are_listed() {
    let csharp = "namespace Shop\n{\n    public class Cart\n    {\n        public int Count { get; }\n        public void Add(int n)\n        {\n            var x = Sum(n);\n        }\n    }\n}\n";
    assert_eq!(
        rows("Cart.cs", csharp),
        vec![
            row("Cart", "class", 3, 0),
            row("Count", "constant", 5, 1),
            row("Add", "method", 6, 1),
        ]
    );
    let python = "class Cart:\n    def add(self):\n        def inner():\n            pass\ndef مجموع():\n    pass\n";
    assert_eq!(
        rows("cart.py", python),
        vec![
            row("Cart", "class", 1, 0),
            row("add", "function", 2, 1),
            row("مجموع", "function", 5, 0),
        ]
    );
    assert_eq!(
        rows("a.md", "# Title\n```\n# not one\n```\n## Part ##\n"),
        vec![row("Title", "heading", 1, 0), row("Part", "heading", 5, 1)]
    );
    assert!(rows("a.bin", "function a() {}").is_empty());
}

#[test]
fn the_local_outline_shows_at_once_and_a_missing_server_leaves_it() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.folder = Some(std::env::temp_dir().to_string_lossy().into_owned());
    let path = "src/totals.ts".to_string();
    app.files.tabs.push(OpenTab {
        path: path.clone(),
        body: TabBody::Loading,
        line: None,
        column: None,
    });
    app.files.active = Some(0);
    app.files.editors.insert(
        path.clone(),
        EditorDocument::from_bytes(b"export function lineTotal() {}\n", &path).expect("loads"),
    );

    let _ = app::update(&mut app, Msg::Files(FilesMsg::OutlineRefresh));
    assert_eq!(app.files.outline_symbols.len(), 1);
    assert!(!app.files.outline_loading);
    let run = app.files.outline_request_number;

    for answer in [Err("No server.".to_string()), Ok(Vec::new())] {
        app.files.outline_request = Some((path.clone(), run));
        let _ = app::update(
            &mut app,
            Msg::Files(FilesMsg::OutlineLoaded(path.clone(), run, answer)),
        );
        assert_eq!(app.files.outline_symbols.len(), 1);
        assert!(app.files.outline_error.is_none());
    }

    let server = OutlineSymbol {
        name: "fromServer".into(),
        kind: "function".into(),
        line: 1,
        depth: 0,
    };
    app.files.outline_request = Some((path.clone(), run));
    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::OutlineLoaded(path, run, Ok(vec![server]))),
    );
    assert_eq!(app.files.outline_symbols[0].name, "fromServer");
}
