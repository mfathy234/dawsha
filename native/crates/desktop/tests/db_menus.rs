//! The right-click menus of a table and a cell, and their keyboard way.
mod db_support;

use dawsha_desktop::app::{self, App, Context, DbMsg, DocKind, GridMsg, Msg};
use db_support::*;
use iced::keyboard::{key::Named, Key, Modifiers};

fn press(app: &mut App, key: Named, modifiers: Modifiers) {
    let event = iced::keyboard::Event::KeyPressed {
        key: Key::Named(key),
        modified_key: Key::Named(key),
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    };
    let task = app::update(app, Msg::Key(event));
    drive(app, task);
}

#[test]
fn the_menu_key_opens_the_picked_cells_menu_and_arrows_choose() {
    let _one = lock();
    let (mut app, _file) = ready("menu-cell");
    let _ = app::update(&mut app, Msg::SetLayout(app::Layout::Databases));
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    grid(&mut app, GridMsg::Pick(0, 1));
    press(&mut app, Named::F10, Modifiers::SHIFT);
    let menu = app.db.context.as_ref().expect("open");
    assert_eq!(menu.on, Context::Cell(0, 1));
    assert!(menu.keyboard);
    for _ in 0..4 {
        press(&mut app, Named::ArrowDown, Modifiers::empty());
    }
    press(&mut app, Named::Enter, Modifiers::empty());
    assert!(app.db.context.is_none());
    assert!(app
        .db
        .active_doc()
        .is_some_and(|d| d.grid.editing.is_some()));
    press(&mut app, Named::Escape, Modifiers::empty());
    press(&mut app, Named::ContextMenu, Modifiers::empty());
    press(&mut app, Named::Escape, Modifiers::empty());
    assert!(app.db.context.is_none());
    press(&mut app, Named::Enter, Modifiers::SHIFT);
    assert!(app.db.inspect.is_some());
}

#[test]
fn a_right_press_picks_the_cell_and_a_tables_menu_queries_it() {
    let _one = lock();
    let (mut app, _file) = ready("menu-table");
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    send(&mut app, DbMsg::Context(Context::Cell(2, 1)));
    assert_eq!(
        app.db.active_doc().and_then(|d| d.grid.picked),
        Some((2, 1))
    );
    send(&mut app, DbMsg::Context(Context::Table("Orders".into())));
    send(
        &mut app,
        DbMsg::ContextRun(Box::new(DbMsg::QueryNamed("Orders".into()))),
    );
    let doc = app.db.active_doc().expect("open");
    assert!(matches!(doc.kind, DocKind::Query { .. }));
    assert!(doc.editor.text().contains("\"Orders\""));
    assert!(app.db.context.is_none());
}
