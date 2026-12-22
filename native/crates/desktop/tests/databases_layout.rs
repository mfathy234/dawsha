//! Headless layout checks of the Databases page across widths, themes and states.

mod db_support;

use dawsha_desktop::app::{self, App, DbMsg, GridMsg, Layout, Msg};
use dawsha_desktop::settings::Theme;
use dawsha_desktop::view::view;
use db_support::*;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

const WIDTHS: [f32; 3] = [1000.0, 1280.0, 1600.0];

fn layout(app: &App, width: f32) -> Node {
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
        &Limits::new(Size::ZERO, Size::new(width, 768.0)),
    )
}

fn any(node: &Node, test: &dyn Fn(Size) -> bool) -> bool {
    test(node.size()) || node.children().iter().any(|child| any(child, test))
}

fn has_height(node: &Node, height: f32) -> bool {
    any(node, &|size| (size.height - height).abs() < 0.5)
}

fn every_width(app: &mut App, check: &dyn Fn(&Node)) {
    for theme in [Theme::Dark, Theme::Light] {
        app.settings.theme = theme;
        for width in WIDTHS {
            let node = layout(app, width);
            assert!(node.size().width <= width + 0.5);
            check(&node);
        }
    }
}

#[test]
fn empty_loading_and_damaged_states_lay_out() {
    let _one = lock();
    let mut app = new_app();
    let _ = app::update(&mut app, Msg::SetLayout(Layout::Databases));
    every_width(&mut app, &|_| {});
    send(&mut app, DbMsg::Load);
    every_width(&mut app, &|_| {});
    app.db.load_error = Some("The saved connections file is damaged.".into());
    every_width(&mut app, &|_| {});
}

#[test]
fn documents_editing_menus_and_dialogs_lay_out_with_long_and_arabic_names() {
    let _one = lock();
    let file = sqlite(
        "layout",
        "CREATE TABLE \"جدول العملاء الذين لهم اسم طويل جدا للغاية\"(id INTEGER PRIMARY KEY, name TEXT);
         CREATE TABLE Customers(CustomerId INTEGER PRIMARY KEY, FullName TEXT, Email TEXT);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<400)
         INSERT INTO Customers SELECT i, 'ليلى الحداد', 'someone@a-very-long-domain.example' FROM n;",
    );
    let mut app = new_app();
    let _ = app::update(&mut app, Msg::SetLayout(Layout::Databases));
    send(&mut app, DbMsg::Load);
    add_connection(
        &mut app,
        "A connection with a very long name متجر",
        &file,
        false,
    );
    every_width(&mut app, &|_| {});
    send(&mut app, DbMsg::ToggleTable("Customers".into()));
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    every_width(&mut app, &|node| {
        assert!(has_height(node, 30.0), "grid rows");
        assert!(has_height(node, 44.0), "one-line bar");
    });
    paste(&mut app, 0, 1, "changed");
    grid(&mut app, GridMsg::Edit(1, 1));
    grid(&mut app, GridMsg::Scrolled(40.0, 3000.0));
    every_width(&mut app, &|node| assert!(has_height(node, 44.0)));
    for menu in [
        dawsha_desktop::app::DbMenu::Connections,
        dawsha_desktop::app::DbMenu::Export,
    ] {
        send(&mut app, DbMsg::Menu(Some(menu)));
        every_width(&mut app, &|_| {});
        send(&mut app, DbMsg::Menu(None));
    }
    grid(&mut app, GridMsg::Mode(dawsha_desktop::app::Mode::Columns));
    every_width(&mut app, &|_| {});
    send(&mut app, DbMsg::NewQuery);
    every_width(&mut app, &|node| {
        assert!(has_height(node, app_editor_height()), "editor");
        assert!(has_height(node, 44.0), "one-line bar");
    });
    send(&mut app, DbMsg::AskSave);
    send(&mut app, DbMsg::Run);
    every_width(&mut app, &|_| {});
    app.db.resize_query_editor(300.0);
    assert!(has_height(&layout(&app, 1280.0), 300.0));
    app.db.resize_query_editor(10.0);
    assert_eq!(app.db.query_editor_height, 90.0);
}

fn app_editor_height() -> f32 {
    220.0
}

#[test]
fn only_the_visible_rows_are_built() {
    let _one = lock();
    let file = sqlite(
        "many",
        "CREATE TABLE t(id INTEGER PRIMARY KEY, n TEXT);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<500)
         INSERT INTO t SELECT i, 'x' FROM n;",
    );
    let mut app = new_app();
    let _ = app::update(&mut app, Msg::SetLayout(Layout::Databases));
    send(&mut app, DbMsg::Load);
    add_connection(&mut app, "Many", &file, false);
    send(&mut app, DbMsg::OpenTable("t".into(), false));
    fn count(node: &Node) -> usize {
        usize::from((node.size().height - 30.0).abs() < 0.5)
            + node.children().iter().map(count).sum::<usize>()
    }
    let built = count(&layout(&app, 1280.0));
    assert!(built > 20 && built < 500, "{built} boxes of one row height");
}
