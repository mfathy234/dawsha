use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, App};
use dawsha_desktop::mini::{DEFAULT_SIZE, MIN_SIZE};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::mini::mini_window;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.mini_window = Some(window::Id::unique());
    for (id, command) in [(1, "claude"), (2, "powershell.exe")] {
        apply(
            &mut app,
            Message::Info {
                session: SessionId(id),
                command: command.into(),
            },
        );
        apply(
            &mut app,
            Message::Snapshot(Snapshot {
                session: SessionId(id),
                generation: 1,
                seq: 0,
                cols: 20,
                rows: 1,
                lines: vec![String::new()],
                styles: Vec::new(),
                cursor: Cursor { row: 0, col: 0 },
            }),
        );
    }
    app
}

fn layout(app: &App, width: f32) -> Node {
    let mut element = mini_window(app);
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
        &Limits::new(Size::ZERO, Size::new(width, 700.0)),
    )
}

fn children_fit(node: &Node) -> bool {
    node.children().iter().all(|child| {
        child.bounds().x >= -0.5
            && child.bounds().x + child.size().width <= node.size().width + 0.5
            && children_fit(child)
    })
}

#[test]
fn mini_controls_fit_at_default_and_smallest_width() {
    let app = app();
    assert_eq!(DEFAULT_SIZE.width, 360.0);
    assert_eq!(MIN_SIZE.width, 300.0);
    for width in [DEFAULT_SIZE.width, MIN_SIZE.width] {
        let node = layout(&app, width);
        assert!(
            children_fit(&node),
            "a Mini control is clipped at {width}px"
        );
    }
}
