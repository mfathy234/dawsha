//! The account card's menu, rename and drag: how each one ends.

use dawsha_desktop::accounts_view::{AccountRow, AccountsView};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::PanelTab;
use dawsha_desktop::settings::Settings;
use dawsha_desktop::ui::popover::place;
use dawsha_desktop::ui::{on_escape, on_release_anywhere};
use iced::advanced::layout::{Layout, Limits};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::advanced::{clipboard, mouse, Shell};
use iced::keyboard::{self, key::Named, Key, Location};
use iced::{Element, Event, Pixels, Point, Rectangle, Size};

fn escape() -> keyboard::Event {
    let key = Key::Named(Named::Escape);
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: Location::Standard,
        modifiers: keyboard::Modifiers::default(),
        text: None,
        repeat: false,
    }
}

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.panel.open = true;
    app.panel.tab = PanelTab::Accounts;
    let row = |id: &str| AccountRow {
        id: id.into(),
        name: id.into(),
        label: id.into(),
        email: format!("{id}@example.test"),
        plan: None,
        organization: None,
        age: None,
        color: "blue".into(),
        active: false,
        enabled: true,
        needs_login: false,
        limits: Vec::new(),
    };
    app.panel.accounts.view = Some(AccountsView {
        available: true,
        rows: vec![row("one"), row("two")],
        ..AccountsView::default()
    });
    app
}

#[test]
fn a_drag_let_go_outside_every_card_changes_nothing() {
    let mut app = app();
    let _ = update(&mut app, Msg::AccountDragStart("one".into()));
    let _ = update(&mut app, Msg::AccountDragOver("two".into()));
    let _ = update(&mut app, Msg::AccountDragCancel);
    assert!(app.panel.accounts.drag_source.is_none());
    assert!(app.panel.accounts.drag_target.is_none());
    assert!(!app.accounts.busy(), "no reorder was asked for");
}

#[test]
fn escape_closes_the_menu_and_cancels_a_rename() {
    let mut app = app();
    let _ = update(&mut app, Msg::AccountMenu(Some("one".into())));
    let _ = update(&mut app, Msg::Key(escape()));
    assert!(app.panel.accounts.account_menu.is_none());

    let _ = update(&mut app, Msg::EditAccountLabel(Some("one".into())));
    assert_eq!(app.panel.accounts.editing_label, "one");
    let _ = update(&mut app, Msg::Key(escape()));
    assert!(app.panel.accounts.editing_id.is_none());
    assert!(!app.accounts.busy());
}

#[test]
fn enter_saves_the_name_and_a_busy_tab_keeps_what_was_typed() {
    let mut app = app();
    let _ = update(&mut app, Msg::EditAccountLabel(Some("one".into())));
    let _ = update(&mut app, Msg::AccountLabelDraft("عمل".into()));
    app.panel.accounts.busy = true;
    let _ = update(&mut app, Msg::SaveAccountLabel);
    assert_eq!(app.panel.accounts.editing_label, "عمل");
    assert!(app.panel.accounts.editing_id.is_some());
    app.panel.accounts.busy = false;
    let _ = update(&mut app, Msg::SaveAccountLabel);
    assert!(app.panel.accounts.editing_id.is_none());
    assert!(app.accounts.busy());
}

#[test]
fn the_menu_opens_above_when_there_is_no_room_below() {
    let window = Size::new(1000.0, 600.0);
    let menu = Size::new(220.0, 300.0);
    let button = |y| Rectangle::new(Point::new(960.0, y), Size::new(28.0, 28.0));
    assert_eq!(place(button(100.0), menu, window), (768.0, 132.0));
    assert_eq!(place(button(500.0), menu, window), (768.0, 196.0));
}

/// What `element` says when `event` reaches it with the pointer outside the window.
fn heard(mut element: Element<'_, u8>, event: Event) -> Vec<u8> {
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer");
    let mut tree = Tree::new(&element);
    let size = Size::new(100.0, 100.0);
    let node = element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
    let mut messages = Vec::new();
    let mut shell = Shell::new(&mut messages);
    element.as_widget_mut().update(
        &mut tree,
        &event,
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &renderer,
        &mut clipboard::Null,
        &mut shell,
        &Rectangle::with_size(size),
    );
    messages
}

#[test]
fn the_wrappers_hear_a_release_outside_and_escape() {
    let space = || iced::widget::Space::new();
    let up = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    assert_eq!(
        heard(on_release_anywhere(space(), Some(1)), up.clone()),
        [1]
    );
    assert!(heard(on_release_anywhere(space(), None), up).is_empty());
    assert_eq!(heard(on_escape(space(), 2), Event::Keyboard(escape())), [2]);
}
