//! Selected thread text copies as it reads, and its keys never reach the agent.

use dawsha_chat::Turn;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::chat_select::selected_text;
use dawsha_desktop::app::chat_view::ChatViewMsg;
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::chat_select::{Pos, SelectMsg};
use dawsha_desktop::settings::Settings;
use iced::keyboard::{self, key, Key, Location, Modifiers};

const SESSION: SessionId = SessionId(1);

fn turn(role: &str, text: &str) -> Turn {
    Turn {
        role: role.into(),
        text: text.into(),
        ..Turn::default()
    }
}

fn screen() -> Snapshot {
    Snapshot {
        session: SESSION,
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 4,
        lines: vec![String::new(); 4],
        styles: vec![],
        cursor: Cursor { row: 0, col: 0 },
    }
}

fn chat() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply(&mut app, Message::Snapshot(screen()));
    apply(
        &mut app,
        Message::Info {
            session: SESSION,
            command: "claude".into(),
        },
    );
    let _ = update(&mut app, Msg::SetLayout(Layout::Chat));
    let reply = "Two steps:\n\n1. Build it\n2. Run `it`\n\n```\ncargo  build\n  --release\n```";
    app.chat.apply_read(
        SESSION,
        vec![turn("user", "مرحبا Claude"), turn("assistant", reply)],
        None,
    );
    app.unsent.clear();
    app
}

fn select(app: &mut App, from: (usize, usize, usize), to: (usize, usize, usize)) {
    let pos = |(row, part, at)| Pos { row, part, at };
    let press = SelectMsg::Press {
        at: iced::Point::ORIGIN,
        from: pos(from),
        to: pos(from),
        shift: false,
    };
    for message in [
        press,
        SelectMsg::Drag {
            to: pos(to),
            at: iced::Point::ORIGIN,
        },
    ] {
        let _ = update(app, Msg::ChatView(ChatViewMsg::Select(message)));
    }
}

fn press(app: &mut App, key: Key, modifiers: Modifiers) {
    let event = keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    };
    let _ = update(app, Msg::Key(event));
}

#[test]
fn a_mixed_selection_copies_in_reading_order() {
    let mut app = chat();
    select(&mut app, (0, 0, 0), (1, 3, 12));
    assert_eq!(
        selected_text(&app),
        "مرحبا Claude\n\nTwo steps:\n\n1. Build it\n2. Run it\n\ncargo  build"
    );
}

#[test]
fn copying_or_leaving_a_selection_sends_the_agent_nothing() {
    let mut app = chat();
    select(&mut app, (1, 0, 0), (1, 0, 3));
    press(
        &mut app,
        Key::Character("c".into()),
        dawsha_desktop::input::PRIMARY,
    );
    press(&mut app, Key::Named(key::Named::Escape), Modifiers::empty());
    press(
        &mut app,
        Key::Character("c".into()),
        dawsha_desktop::input::PRIMARY,
    );
    assert!(app
        .unsent
        .iter()
        .all(|message| !matches!(message, Message::Input { .. })));
}
