//! The plain-folder cleanup warning is visible in the shared window shell and ignores late answers.

use dawsha_desktop::app::{self, App, Layout, Msg};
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
fn plain_folder_cleanup_result_is_global_and_late_results_are_ignored() {
    let root = std::env::temp_dir().join(format!("dawsha-git-notice-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    let folder = root.to_string_lossy().into_owned();
    let cleanup =
        dawsha_workspace::list_cleanup(&folder, &[], &dawsha_workspace::ListOptions::default());
    assert_eq!(
        cleanup.err().as_deref(),
        Some("This project is not a git repository.")
    );
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.folder = Some(folder.clone());
    let without_notice = nodes(&layout(&app));
    drop(app::update(
        &mut app,
        Msg::FolderRepositoryChecked {
            folder: folder.clone(),
            is_repository: false,
        },
    ));
    assert!(app.plain_folder_notice.is_some());
    assert!(nodes(&layout(&app)) > without_notice);

    app.layout = Layout::Files;
    let files_with_notice = nodes(&layout(&app));
    app.plain_folder_notice = None;
    assert!(nodes(&layout(&app)) < files_with_notice);

    app.settings.folder = Some(r"C:\temp\new-project".to_string());
    drop(app::update(
        &mut app,
        Msg::FolderRepositoryChecked {
            folder,
            is_repository: false,
        },
    ));
    assert!(app.plain_folder_notice.is_none());
}
