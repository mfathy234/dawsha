//! The open palette, the shortcut sheet and the restore question laid out in a narrow window.
use dawsha_desktop::app::palette::{CommandMsg, FOOT_HEIGHT, HEAD_HEIGHT, ROW_HEIGHT, TOP};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Rectangle, Size, Vector};

const WINDOW: Size = Size::new(1000.0, 800.0);

fn app() -> App {
    let mut settings = Settings::default();
    for folder in [
        r"C:\w\billing-api-with-a-very-long-project-name-that-goes-on-and-on",
        r"C:\w\مشروع الفواتير",
    ] {
        settings.sidebar.add_folder(folder);
    }
    let mut app = App::new(None, String::new(), settings);
    app.settings_file = None;
    app.window = WINDOW;
    app
}

fn layout(app: &App) -> Node {
    let mut element = dawsha_desktop::view::view(app, window::Id::unique());
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer is available");
    let mut tree = Tree::new(&element);
    tree.diff(&element);
    element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, WINDOW))
}

/// Every node's bounds in window coordinates, with its subtree.
fn walk<'a>(node: &'a Node, origin: Vector, out: &mut Vec<(Rectangle, &'a Node, Vector)>) {
    let bounds = node.bounds() + origin;
    out.push((bounds, node, origin));
    for child in node.children() {
        walk(child, Vector::new(bounds.x, bounds.y), out);
    }
}

fn all(node: &Node) -> Vec<(Rectangle, &Node, Vector)> {
    let mut out = Vec::new();
    walk(node, Vector::new(0.0, 0.0), &mut out);
    out
}

#[test]
fn the_palette_is_centred_640_wide_and_stays_inside_the_window() {
    let mut app = app();
    let _ = update(&mut app, Msg::Commands(CommandMsg::Open));
    let root = layout(&app);
    let nodes = all(&root);
    let (panel, node, origin) = nodes
        .iter()
        .rev()
        .find(|(b, ..)| (b.width - 640.0).abs() < 0.5 && (b.y - TOP).abs() < 0.5)
        .expect("the panel");
    assert!((panel.x - 180.0).abs() < 0.5, "{panel:?}");
    assert!(
        panel.y + panel.height <= WINDOW.height - TOP + 0.5,
        "{panel:?}"
    );
    assert!(panel.height > HEAD_HEIGHT + FOOT_HEIGHT + 10.0 * ROW_HEIGHT);
    let mut inside = Vec::new();
    walk(node, *origin, &mut inside);
    for (bounds, ..) in &inside {
        assert!(bounds.x >= panel.x - 0.5, "{bounds:?}");
        assert!(
            bounds.x + bounds.width <= panel.x + panel.width + 0.5,
            "{bounds:?}"
        );
    }
    let rows = inside
        .iter()
        .filter(|(b, ..)| (b.height - ROW_HEIGHT).abs() < 0.5 && b.width > 600.0)
        .count();
    assert!(rows >= 10, "{rows}");
}

#[test]
fn only_the_rows_in_view_are_built() {
    let mut app = app();
    let _ = update(&mut app, Msg::Commands(CommandMsg::Open));
    let few = all(&layout(&app)).len();
    for index in 0..200 {
        app.settings
            .sidebar
            .add_folder(&format!(r"C:\w\project-{index}"));
    }
    let _ = update(&mut app, Msg::Commands(CommandMsg::Query("start".into())));
    let many = all(&layout(&app)).len();
    assert!(app.keyboard.palette.as_ref().expect("open").len() > 500);
    assert!(many < few + 400, "{few} {many}");
}

#[test]
fn the_sheet_and_the_restore_question_fit() {
    let mut app = app();
    let _ = update(&mut app, Msg::Commands(CommandMsg::OpenSheet));
    let root = layout(&app);
    let sheet = all(&root)
        .into_iter()
        .rev()
        .find(|(b, ..)| (b.width - 620.0).abs() < 0.5)
        .expect("the sheet")
        .0;
    assert!(
        sheet.y >= 0.0 && sheet.y + sheet.height <= WINDOW.height,
        "{sheet:?}"
    );
    let _ = update(&mut app, Msg::Commands(CommandMsg::CloseSheet));
    app.settings.palette_shortcut = "Ctrl+J".into();
    let _ = update(&mut app, Msg::Commands(CommandMsg::AskRestore));
    assert!(all(&layout(&app))
        .iter()
        .any(|(b, ..)| (b.width - 460.0).abs() < 0.5 && b.height < 300.0));
}
