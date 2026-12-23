//! Keyboard focus must never turn one key press into a destructive action.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_desktop::app::{apply, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::ui::focus_nav::{walk, Move};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::operation::{Operation, Outcome};
use iced::advanced::{clipboard, mouse};
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::{window, Event, Pixels, Size};
use iced_runtime::user_interface::{Cache, UserInterface};

#[test]
fn enter_on_the_first_stop_of_the_close_dialog_only_cancels() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply(
        &mut app,
        Message::Info {
            session: SessionId(1),
            command: "claude.exe".to_string(),
        },
    );
    app.confirm_close = Some(SessionId(1));
    let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer");
    let mut ui = UserInterface::build(
        dawsha_desktop::view::view(&app, window::Id::unique()),
        Size::new(1440.0, 900.0),
        Cache::new(),
        &mut renderer,
    );
    let mut operation: Box<dyn Operation<()>> = Box::new(walk::<()>(Move::Next));
    loop {
        ui.operate(&renderer, operation.as_mut());
        match operation.finish() {
            Outcome::Chain(next) => operation = next,
            _ => break,
        }
    }
    let enter = Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: Key::Named(Named::Enter),
        modified_key: Key::Named(Named::Enter),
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
        &[enter],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut sent,
    );
    assert!(matches!(sent.as_slice(), [Msg::CancelClose]), "{sent:?}");
}
