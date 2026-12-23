//! Keyboard rules while a dialog is open: Escape cancels it and nothing behind it, Enter does not
//! confirm it, and pane shortcuts stop at the dialog.
use dawsha_core::ids::SessionId;
use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::files_ui::FilesMode;
use dawsha_desktop::settings::Settings;
use iced::keyboard::{self, key::Named, Key, Location, Modifiers};

fn press(key: Key, modifiers: Modifiers) -> Msg {
    Msg::Key(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

fn escape() -> Msg {
    press(Key::Named(Named::Escape), Modifiers::default())
}

fn enter() -> Msg {
    press(Key::Named(Named::Enter), Modifiers::default())
}

fn ctrl_shift(character: &str) -> Msg {
    press(
        Key::Character(character.into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    )
}

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app
}

#[test]
fn escape_closes_the_close_session_dialog_and_changes_nothing_else() {
    let mut app = app();
    app.confirm_close = Some(SessionId(7));
    app.layout = Layout::Files;
    let mode = app.files.mode;

    let _ = update(&mut app, escape());

    assert_eq!(app.confirm_close, None);
    assert_eq!(app.layout, Layout::Files);
    assert_eq!(app.files.mode, mode);
}

#[test]
fn escape_closes_the_remove_connection_dialog_and_keeps_the_connection() {
    let mut app = app();
    app.layout = Layout::Databases;
    app.db.confirm = Some(dawsha_desktop::app::DbConfirm::RemoveConnection {
        id: "conn-1".to_string(),
        name: "Local".to_string(),
    });
    let selected = app.db.selected.clone();

    let _ = update(&mut app, escape());

    assert!(app.db.confirm.is_none());
    assert_eq!(app.db.selected, selected);
}

#[test]
fn enter_does_not_confirm_the_close_session_dialog() {
    let mut app = app();
    app.confirm_close = Some(SessionId(7));

    let _ = update(&mut app, enter());

    assert_eq!(app.confirm_close, Some(SessionId(7)));
}

#[test]
fn pane_shortcut_does_nothing_while_a_dialog_is_open() {
    let mut app = app();
    app.layout = Layout::Files;
    app.confirm_close = Some(SessionId(7));

    let _ = update(&mut app, ctrl_shift("f"));

    assert_eq!(app.files.mode, FilesMode::Explorer);
    assert_eq!(app.confirm_close, Some(SessionId(7)));
}

#[test]
fn shortcut_runs_again_once_the_dialog_is_closed() {
    let mut app = app();
    app.layout = Layout::Files;
    app.confirm_close = Some(SessionId(7));
    let _ = update(&mut app, escape());

    let _ = update(&mut app, ctrl_shift("f"));

    assert_eq!(app.files.mode, FilesMode::Search);
}
