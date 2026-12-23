//! The outline read from the text itself, and how a server's answer takes its place.

use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesMsg, OpenTab, OutlineSymbol, TabBody};
use dawsha_desktop::settings::Settings;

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
