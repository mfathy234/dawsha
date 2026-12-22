//! Outline refreshes wait for a short pause after the editor changes.

use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::{OpenTab, TabBody};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::advanced::layout::Limits;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};
use std::time::{Duration, Instant};

fn render_files_window(app: &App) {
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
    assert!(node.size().width > 0.0);
}

#[test]
fn an_editor_change_refreshes_outline_after_the_pause() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.tabs.push(OpenTab {
        path: "src/cart.ts".into(),
        body: TabBody::Loading,
        line: None,
        column: None,
    });
    app.files.active = Some(0);
    app.files.editors.insert(
        "src/cart.ts".into(),
        EditorDocument::from_bytes("export const total = ٤٢;".as_bytes(), "src/cart.ts")
            .expect("Arabic source text should load"),
    );

    app.files.last_editor_input = Some(Instant::now());
    let _early = app::update(&mut app, Msg::Tick);
    assert_eq!(app.files.outline_request_number, 0);
    render_files_window(&app);

    app.files.last_editor_input = Some(Instant::now() - Duration::from_millis(450));
    let _settled = app::update(&mut app, Msg::Tick);
    assert_eq!(app.files.outline_request_number, 1);
    assert!(app.files.last_editor_input.is_none());
    render_files_window(&app);
}
