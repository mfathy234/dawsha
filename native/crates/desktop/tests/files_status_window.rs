//! The Files status encoding popup and run configuration remain reachable in the window.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesMsg, OpenTab, TabBody};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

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

fn nodes(node: &Node) -> usize {
    1 + node.children().iter().map(nodes).sum::<usize>()
}

fn send(app: &mut App, message: Msg) {
    drop(app::update(app, message));
}

#[test]
fn status_encoding_opens_as_a_popup_and_run_configuration_is_reachable() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.folder = Some(r"C:\Users\test\مشروع".to_string());
    let path = "src/cart.ts".to_string();
    let document = dawsha_desktop::app::files::editor::EditorDocument::from_bytes(
        b"export const answer: number = 42;",
        &path,
    )
    .expect("small TypeScript document loads");
    app.files.editors.insert(path.clone(), document);
    app.files.tabs.push(OpenTab {
        path,
        body: TabBody::Loading,
        line: None,
        column: None,
    });
    app.files.active = Some(0);
    let before_menu = nodes(&layout(&app));
    send(&mut app, Msg::Files(FilesMsg::EncodingMenuToggle));
    assert!(app.files.encoding_menu_open);
    let with_menu = nodes(&layout(&app));
    assert!(
        with_menu > before_menu,
        "encoding popup nodes: before={before_menu}, after={with_menu}"
    );

    app.files
        .debug
        .configs
        .push(dawsha_debug::model::RunConfig {
            id: "project#start".to_string(),
            name: "Start project".to_string(),
            app: "project".to_string(),
            group: "package.json".to_string(),
            group_short: "npm".to_string(),
            kind: dawsha_debug::model::ConfigKind::Node,
            source: "package.json".to_string(),
            cwd: ".".to_string(),
            url: None,
            can_debug: true,
            can_hot: true,
            custom: false,
            entry: None,
            command: "npm start".to_string(),
            args: String::new(),
            env: Vec::new(),
        });
    app.files.debug.selected = Some("project#start".to_string());
    let with_run_configuration = layout(&app);
    assert!(nodes(&with_run_configuration) > before_menu);
}
