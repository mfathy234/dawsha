//! A key no field used goes to the terminal only while a terminal is on the screen.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::settings::Settings;
use iced::keyboard::{key, Event, Key, Location, Modifiers};

fn app_on(layout: Layout) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    apply(
        &mut app,
        Message::Info {
            session: SessionId(1),
            command: "claude".into(),
        },
    );
    apply(
        &mut app,
        Message::Snapshot(Snapshot {
            session: SessionId(1),
            generation: 1,
            seq: 0,
            cols: 20,
            rows: 4,
            lines: vec![String::new(); 4],
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    app.layout = layout;
    app.unsent.clear();
    app
}

fn press(key: Key, text: Option<&str>) -> Msg {
    Msg::Key(Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: text.map(Into::into),
        repeat: false,
    })
}

fn typed(app: &mut App) -> usize {
    for message in [
        press(Key::Named(key::Named::Enter), Some("\r")),
        press(Key::Character("y".into()), Some("y")),
    ] {
        let _ = update(app, message);
    }
    app.unsent
        .iter()
        .filter(|message| matches!(message, Message::Input { .. }))
        .count()
}

#[test]
fn typing_reaches_the_terminal_while_it_is_shown() {
    for layout in [Layout::Grid, Layout::Focus] {
        assert_eq!(typed(&mut app_on(layout)), 2, "{layout:?}");
    }
}

#[test]
fn typing_on_another_page_never_reaches_the_hidden_terminal() {
    for layout in [
        Layout::Chat,
        Layout::Home,
        Layout::Missions,
        Layout::Services,
        Layout::Delivery,
        Layout::Files,
        Layout::Tools,
        Layout::Http,
        Layout::Databases,
    ] {
        assert_eq!(typed(&mut app_on(layout)), 0, "{layout:?}");
    }
}

#[test]
fn typing_in_settings_never_reaches_the_terminal_behind_them() {
    let mut app = app_on(Layout::Grid);
    app.show_settings = true;
    assert_eq!(typed(&mut app), 0);
}
