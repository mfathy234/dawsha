//! Ctrl+P opens the separate project-file picker without changing the tree filter.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::FilesMsg;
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

#[test]
fn ctrl_p_opens_a_separate_file_picker_that_filters_and_opens_a_project_file() {
    let root = std::env::temp_dir().join(format!("dawsha-goto-window-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.folder = Some(root.to_string_lossy().into_owned());
    app.files.listing = Some(dawsha_files::ExplorerListing {
        files: vec![
            "src/cart.ts".into(),
            "src/ملف.ts".into(),
            "README.md".into(),
        ],
        truncated: false,
        repo: false,
        prefix: String::new(),
        ignored: Vec::new(),
        ignored_more: 0,
    });
    app.files.file_filter = "README".into();
    let before = nodes(&layout(&app));

    let _task = app::update(&mut app, Msg::Files(FilesMsg::FocusFileFilter));
    assert!(app.files.go_to_open);
    assert_eq!(app.files.go_to_results.len(), 3);
    assert!(nodes(&layout(&app)) > before);

    let _task = app::update(&mut app, Msg::Files(FilesMsg::GoToQuery("cart".into())));
    assert_eq!(app.files.go_to_results, ["src/cart.ts"]);
    assert_eq!(
        app.files.file_filter, "README",
        "picker text must not replace tree filter"
    );

    let _read = app::update(
        &mut app,
        Msg::Files(FilesMsg::GoToChoose("src/cart.ts".into())),
    );
    assert_eq!(app.files.active_path(), Some("src/cart.ts"));
    assert!(!app.files.go_to_open);
}
