//! Keyboard focus must never turn one key press into a destructive action.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::ui::focus_nav::{walk, Move};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::operation::{Operation, Outcome};
use iced::advanced::{clipboard, mouse};
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::{window, Event, Pixels, Size};
use iced_runtime::user_interface::{Cache, UserInterface};

/// The app with one running session, its screen shown.
fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    let session = SessionId(1);
    let command = "claude.exe".to_string();
    apply(&mut app, Message::Info { session, command });
    let snapshot = Snapshot {
        session,
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 2,
        lines: vec![String::new(); 2],
        styles: vec![],
        cursor: Cursor { row: 0, col: 0 },
    };
    apply(&mut app, Message::Snapshot(snapshot));
    app
}

/// What the window sends for one key, after Tab when `tab`.
fn sent(app: &App, tab: bool, named: Named) -> Vec<Msg> {
    let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer");
    let mut ui = UserInterface::build(
        dawsha_desktop::view::view(app, window::Id::unique()),
        Size::new(1440.0, 900.0),
        Cache::new(),
        &mut renderer,
    );
    if tab {
        let mut operation: Box<dyn Operation<()>> = Box::new(walk::<()>(Move::Next));
        loop {
            ui.operate(&renderer, operation.as_mut());
            match operation.finish() {
                Outcome::Chain(next) => operation = next,
                _ => break,
            }
        }
    }
    let press = Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modified_key: Key::Named(named),
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers: Modifiers::default(),
        text: None,
        repeat: false,
    });
    let mut sent: Vec<Msg> = Vec::new();
    let _ = ui.update(
        &[press],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut sent,
    );
    sent
}

#[test]
fn enter_on_the_first_stop_of_the_close_dialog_only_cancels() {
    let mut app = app();
    app.confirm_close = Some(SessionId(1));
    let sent = sent(&app, true, Named::Enter);
    assert!(matches!(sent.as_slice(), [Msg::CancelClose]), "{sent:?}");
}

#[test]
fn escape_closes_an_open_menu_and_never_reaches_the_agent_behind_it() {
    let mut app = app();
    app.show_more = true;
    let sent = sent(&app, false, Named::Escape);
    assert!(matches!(sent.as_slice(), [Msg::ToggleMore]), "{sent:?}");
}
