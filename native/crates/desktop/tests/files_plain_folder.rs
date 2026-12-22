//! A plain folder stays quiet when the background cleanup reader cannot find a repository.

use dawsha_desktop::app::{App, Layout};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

fn layout_nodes(app: &App) -> usize {
    let mut element = view(app, window::Id::unique());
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
        &Limits::new(Size::ZERO, Size::new(1280.0, 800.0)),
    );
    count_nodes(&node)
}

fn count_nodes(node: &Node) -> usize {
    1 + node.children().iter().map(count_nodes).sum::<usize>()
}

#[test]
fn plain_folder_reader_answer_does_not_create_a_window_notice() {
    let root = std::env::temp_dir().join(format!("dawsha-plain-folder-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    let folder = root.to_string_lossy().into_owned();
    let result =
        dawsha_workspace::list_cleanup(&folder, &[], &dawsha_workspace::ListOptions::default());
    assert_eq!(
        result.err().as_deref(),
        Some("This project is not a git repository.")
    );

    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.folder = Some(folder);
    for layout in [
        Layout::Grid,
        Layout::Files,
        Layout::Chat,
        Layout::Databases,
        Layout::Delivery,
    ] {
        app.layout = layout;
        assert!(layout_nodes(&app) > 0, "layout {layout:?} did not render");
        assert!(app.status.is_empty());
        assert!(app.delivery.notice.is_none());
        assert!(app.files.notice.is_none());
    }
}
