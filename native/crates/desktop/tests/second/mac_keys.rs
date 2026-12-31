//! On a Mac the app's shortcuts are Command's: Control with a letter is the shell's.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::palette::CommandMsg;
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::input::PRIMARY;
use dawsha_desktop::selection::{Point, Selection};
use dawsha_desktop::settings::Settings;
use iced::advanced::clipboard::{self, Clipboard};
use iced::advanced::mouse;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::operation::{focusable, Operation};
use iced::futures::{FutureExt, StreamExt};
use iced::keyboard::{self, key, key::Named, Key, Location, Modifiers};
use iced::{event, window, Pixels, Size};
use iced_runtime::user_interface::{Cache, UserInterface};

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.window = Size::new(1440.0, 900.0);
    let session = SessionId(1);
    let command = "/bin/zsh".to_string();
    apply(&mut app, Message::Info { session, command });
    let snapshot = Snapshot {
        session,
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 2,
        lines: vec!["hello".into(), String::new()],
        styles: Vec::new(),
        cursor: Cursor { row: 1, col: 0 },
    };
    apply(&mut app, Message::Snapshot(snapshot));
    app.unsent.clear();
    app
}

fn event(letter: &str, modifiers: Modifiers) -> keyboard::Event {
    let key = Key::Character(letter.into());
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    }
}

/// The text the press puts on the clipboard.
fn press(app: &mut App, letter: &str, modifiers: Modifiers) -> Vec<String> {
    let task = update(app, Msg::Key(event(letter, modifiers)));
    let Some(stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    // Whatever waits for a window's answer is left waiting.
    let written = stream.filter_map(|action| async {
        match action {
            iced_runtime::Action::Clipboard(iced_runtime::clipboard::Action::Write {
                contents,
                ..
            }) => Some(contents),
            _ => None,
        }
    });
    Box::pin(written)
        .next()
        .now_or_never()
        .flatten()
        .into_iter()
        .collect()
}

fn sent(app: &App) -> Vec<u8> {
    app.unsent
        .iter()
        .flat_map(|message| match message {
            Message::Input { bytes, .. } => bytes.clone(),
            _ => Vec::new(),
        })
        .collect()
}

fn select_hello(app: &mut App) {
    let from = Selection::new(Point { row: 0, col: 0 });
    app.panes[0].selection = Some(from.extended(Point { row: 0, col: 4 }));
}

#[test]
fn control_letters_reach_the_shell_and_open_nothing() {
    for (letter, byte) in [
        ("c", 3),
        ("d", 4),
        ("k", 11),
        ("r", 18),
        ("w", 23),
        ("a", 1),
        ("e", 5),
        ("n", 14),
        ("p", 16),
        ("t", 20),
        ("v", 22),
    ] {
        let mut app = app();
        assert!(press(&mut app, letter, Modifiers::CTRL).is_empty());
        assert_eq!(sent(&app), [byte], "Control+{letter}");
        assert!(app.keyboard.palette.is_none(), "Control+{letter}");
        assert!(!app.show_new && !app.show_resume, "Control+{letter}");
    }
}

#[test]
fn control_c_interrupts_even_with_a_selection_and_command_c_copies_it() {
    let mut app = app();
    select_hello(&mut app);
    assert!(press(&mut app, "c", Modifiers::CTRL).is_empty());
    assert_eq!(sent(&app), [3]);

    app.unsent.clear();
    select_hello(&mut app);
    assert_eq!(press(&mut app, "c", PRIMARY), ["hello"]);
    assert!(press(&mut app, "c", PRIMARY).is_empty(), "nothing selected");
    assert!(sent(&app).is_empty());
}

#[test]
fn command_v_pastes_and_command_k_opens_the_palette() {
    let mut app = app();
    let mut asked =
        iced_runtime::task::into_stream(update(&mut app, Msg::Key(event("v", PRIMARY))))
            .expect("the clipboard is asked");
    let first = iced::futures::executor::block_on(asked.next());
    assert!(matches!(
        first,
        Some(iced_runtime::Action::Clipboard(
            iced_runtime::clipboard::Action::Read { .. }
        ))
    ));
    assert!(sent(&app).is_empty(), "the clipboard is read first");
    let _ = update(&mut app, Msg::Paste(Some("ls".into())));
    let pasted = app.unsent.iter().any(|message| {
        matches!(message, Message::Paste { text, .. } | Message::PasteText { text, .. } if text == "ls")
    });
    assert!(pasted, "{:?}", app.unsent);
    app.unsent.clear();
    let _ = press(&mut app, "k", PRIMARY);
    assert!(app.keyboard.palette.is_some());
    assert!(sent(&app).is_empty());
}

#[test]
fn the_recorder_takes_command_and_refuses_control_itself() {
    let mut app = app();
    app.show_settings = true;
    let record = CommandMsg::Record("view.home".into());
    let _ = update(&mut app, Msg::Commands(record));
    let _ = press(&mut app, "y", Modifiers::CTRL | Modifiers::SHIFT);
    assert!(app.keyboard.settings.recording.is_some());
    assert!(app.keyboard.settings.notice.is_some());
    let _ = press(&mut app, "y", PRIMARY | Modifiers::SHIFT);
    assert_eq!(app.settings.keybindings["view.home"], "Ctrl+Shift+Y");
    let shown = dawsha_desktop::commands::shortcut_for(&app, "view.home");
    assert_eq!(shown.as_deref(), Some("Cmd+Shift+Y"));
}

struct Board(Option<String>);

impl Clipboard for Board {
    fn read(&self, _kind: clipboard::Kind) -> Option<String> {
        self.0.clone()
    }
    fn write(&mut self, _kind: clipboard::Kind, contents: String) {
        self.0 = Some(contents);
    }
}

/// The app with the terminal's find field on screen, and what its window does with `presses`.
fn in_window(focus: bool, presses: &[keyboard::Event], board: &mut Board) -> (Vec<bool>, Vec<Msg>) {
    let mut app = app();
    let _ = press(&mut app, "f", PRIMARY | Modifiers::SHIFT);
    let (_, find) = app.term.find.as_mut().expect("find is open");
    find.query = "needle".into();
    let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer");
    let mut ui = UserInterface::build(
        dawsha_desktop::view::view(&app, window::Id::unique()),
        app.window,
        Cache::new(),
        &mut renderer,
    );
    if focus {
        let mut to: Box<dyn Operation<()>> = Box::new(focusable::focus("term-find".into()));
        ui.operate(&renderer, to.as_mut());
    }
    let mut sent = Vec::new();
    let mut captured = Vec::new();
    for press in presses {
        let (_, statuses) = ui.update(
            &[
                iced::Event::Keyboard(keyboard::Event::ModifiersChanged(match press {
                    keyboard::Event::KeyPressed { modifiers, .. } => *modifiers,
                    _ => Modifiers::empty(),
                })),
                iced::Event::Keyboard(press.clone()),
            ],
            mouse::Cursor::Unavailable,
            &mut renderer,
            board,
            &mut sent,
        );
        captured.push(statuses[1] == event::Status::Captured);
    }
    (captured, sent)
}

#[test]
fn a_text_field_keeps_control_letters_from_the_terminal_behind_it() {
    let presses = ["c", "k", "d", "a", "w"].map(|letter| event(letter, Modifiers::CTRL));
    let (captured, _) = in_window(true, &presses, &mut Board(None));
    assert_eq!(captured, [true; 5]);
    let (captured, _) = in_window(false, &presses, &mut Board(None));
    assert_eq!(captured, [false; 5], "no field has the keyboard");
}

#[test]
fn command_copies_and_pastes_in_a_text_field() {
    let mut board = Board(None);
    let copy = [event("a", PRIMARY), event("c", PRIMARY)];
    let (captured, _) = in_window(true, &copy, &mut board);
    assert_eq!(captured, [true; 2]);
    assert_eq!(board.0.as_deref(), Some("needle"));
    let mut board = Board(Some("pasted".into()));
    let paste = [event("a", PRIMARY), event("v", PRIMARY)];
    let (captured, sent) = in_window(true, &paste, &mut board);
    assert_eq!(captured, [true; 2]);
    assert!(format!("{sent:?}").contains("pasted"), "{sent:?}");
}

#[test]
fn named_keys_with_control_keep_working() {
    let mut app = app();
    let _ = update(
        &mut app,
        Msg::Key(keyboard::Event::KeyPressed {
            key: Key::Named(Named::ArrowLeft),
            modified_key: Key::Named(Named::ArrowLeft),
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: Modifiers::CTRL,
            text: None,
            repeat: false,
        }),
    );
    assert_eq!(sent(&app), b"\x1b[1;5D");
}
