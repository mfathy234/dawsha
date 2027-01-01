//! On a Mac the app's shortcuts are Command's: Control with a letter is the shell's.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::palette::CommandMsg;
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::files_ui::TabBody;
use dawsha_desktop::input::{bytes_for, is_paste, meant, PRIMARY};
use dawsha_desktop::selection::{Point, Selection};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::shortcuts::{self, bind, Conflict};
use dawsha_editor::Selections;
use iced::advanced::clipboard::{self, Clipboard};
use iced::advanced::mouse;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::operation::{focusable, Operation};
use iced::futures::{FutureExt, StreamExt};
use iced::keyboard::{self, key, key::Named, Key, Location, Modifiers};
use iced::widget::text_editor;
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

fn full(key: Key, code: key::Code, modifiers: Modifiers, text: Option<&str>) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: key::Physical::Code(code),
        location: Location::Standard,
        modifiers,
        text: text.map(Into::into),
        repeat: false,
    }
}

fn named(named: Named, modifiers: Modifiers) -> keyboard::Event {
    let code = key::Code::F24;
    full(Key::Named(named), code, modifiers, None)
}

/// Files with one open text and the keyboard in it.
fn editing(text: &str) -> App {
    let mut app = app();
    app.layout = Layout::Files;
    let (index, _) = app.files.open_tab("note.txt", None);
    app.files.tabs[index].body = TabBody::Loading;
    let document = EditorDocument::from_bytes(text.as_bytes(), "note.txt").expect("loads");
    app.files.editors.insert("note.txt".into(), document);
    app.files.editor_focus = true;
    let end = Selections::at(text.chars().count());
    app.files
        .editors
        .get_mut("note.txt")
        .expect("open")
        .editor
        .set_selections(end);
    app
}

fn head(app: &App) -> usize {
    app.files.editors["note.txt"]
        .editor
        .selections()
        .primary()
        .head
}

fn content(app: &App) -> String {
    app.files.editors["note.txt"].editor.text()
}

#[test]
fn an_option_shortcut_is_read_from_the_key_and_not_from_the_letter_option_makes() {
    // What the window library reports for Option+R on a US keyboard.
    let press = shortcuts::key_press(
        &Key::Character("r".into()),
        key::Physical::Code(key::Code::KeyR),
        Modifiers::ALT,
    )
    .expect("a key");
    assert!(shortcuts::matches_binding(&press, &bind("Alt+R")));
}

#[test]
fn a_shortcut_typed_with_option_is_understood() {
    let read = |text| shortcuts::parse_shortcut(text).map(|key| shortcuts::format_shortcut(&key));
    assert_eq!(read("Cmd+Option+K").as_deref(), Some("Ctrl+Alt+K"));
    assert_eq!(read("option+5").as_deref(), Some("Alt+5"));
}

#[test]
fn keys_macos_keeps_cannot_be_given_to_a_command() {
    for (letter, extra) in [
        ("q", Modifiers::empty()),
        ("h", Modifiers::empty()),
        ("h", Modifiers::ALT),
        ("m", Modifiers::empty()),
        ("c", Modifiers::empty()),
        ("4", Modifiers::SHIFT),
    ] {
        let mut app = app();
        app.show_settings = true;
        let record = CommandMsg::Record("view.home".into());
        let _ = update(&mut app, Msg::Commands(record));
        let _ = press(&mut app, letter, PRIMARY | extra);
        let pending = app.keyboard.settings.pending.as_ref();
        assert!(
            pending.is_some_and(|p| matches!(p.conflicts[0], Conflict::Reserved { .. })),
            "{letter}"
        );
        assert!(app.settings.keybindings.is_empty(), "{letter}");
    }
}

#[test]
fn option_with_an_accent_key_alone_cannot_be_recorded() {
    let mut app = app();
    app.show_settings = true;
    let _ = update(
        &mut app,
        Msg::Commands(CommandMsg::Record("view.home".into())),
    );
    let _ = press(&mut app, "e", Modifiers::ALT);
    assert!(app.keyboard.settings.notice.is_some());
    let _ = press(&mut app, "e", PRIMARY | Modifiers::ALT | Modifiers::SHIFT);
    assert_eq!(app.settings.keybindings["view.home"], "Ctrl+Shift+Alt+E");
}

#[test]
fn no_default_needs_a_key_macos_keeps() {
    let kept = shortcuts::reserved_keys("");
    for def in dawsha_desktop::commands::DEFS {
        let first = dawsha_desktop::commands::default_keys(def)
            .into_iter()
            .next();
        let Some(first) = first else { continue };
        assert!(
            !kept.iter().any(|item| item.keys.contains(&first)),
            "{}",
            def.id
        );
        let desktop = ["F11", "Shift+F11"].map(bind);
        assert!(!desktop.contains(&first), "{}", def.id);
    }
}

#[test]
fn an_arabic_keyboard_keeps_command_and_control_keys() {
    let paste = full(Key::Character("ر".into()), key::Code::KeyV, PRIMARY, None);
    assert!(is_paste(&meant(paste)));
    let stop = full(
        Key::Character("ؤ".into()),
        key::Code::KeyC,
        Modifiers::CTRL,
        Some("\u{3}"),
    );
    assert_eq!(bytes_for(&meant(stop)), Some(vec![3]));
    let settings = full(Key::Character("و".into()), key::Code::Comma, PRIMARY, None);
    let mut app = app();
    let _ = update(&mut app, Msg::Key(meant(settings)));
    assert!(app.show_settings);
    let typed = full(
        Key::Character("ر".into()),
        key::Code::KeyV,
        Modifiers::empty(),
        Some("ر"),
    );
    assert_eq!(bytes_for(&meant(typed)), Some("ر".as_bytes().to_vec()));
}

#[test]
fn the_editor_moves_and_deletes_as_every_mac_text_does() {
    let text = "one two\nthree four";
    let shift = Modifiers::SHIFT;
    for (key, modifiers, at) in [
        (Named::ArrowLeft, PRIMARY, 8),
        (Named::ArrowLeft, Modifiers::ALT, 14),
        (Named::ArrowUp, PRIMARY, 0),
        (Named::ArrowLeft, Modifiers::ALT | shift, 14),
    ] {
        let mut app = editing(text);
        let _ = update(&mut app, Msg::Key(named(key, modifiers)));
        assert_eq!(head(&app), at, "{key:?} {modifiers:?}");
        let selected = !app.files.editors["note.txt"]
            .editor
            .selections()
            .primary()
            .is_empty();
        assert_eq!(selected, modifiers.shift());
    }
    let mut app = editing(text);
    for (key, modifiers, at) in [
        (Named::ArrowUp, PRIMARY, 0),
        (Named::ArrowRight, PRIMARY, 7),
        (Named::ArrowDown, PRIMARY, 18),
    ] {
        let _ = update(&mut app, Msg::Key(named(key, modifiers)));
        assert_eq!(head(&app), at, "{key:?}");
    }
    for (modifiers, left) in [
        (Modifiers::ALT, "one two\nthree "),
        (PRIMARY, "one two\n"),
        (Modifiers::empty(), "one two\nthree fou"),
    ] {
        let mut app = editing(text);
        let _ = update(&mut app, Msg::Key(named(Named::Backspace, modifiers)));
        assert_eq!(content(&app), left, "{modifiers:?}");
    }
}

#[test]
fn the_editor_takes_what_option_types() {
    // Option+5 is "[" on a German keyboard.
    let mut app = editing("a");
    let bracket = full(
        Key::Character("5".into()),
        key::Code::Digit5,
        Modifiers::ALT,
        Some("["),
    );
    let _ = update(&mut app, Msg::Key(bracket));
    assert_eq!(content(&app), "a[");
}

#[test]
fn command_option_f_replaces_because_command_h_hides_the_app() {
    let mut app = editing("a");
    let _ = press(&mut app, "f", PRIMARY | Modifiers::ALT);
    assert!(app.files.find_open && app.files.editor_ui.replace_shown);
}

#[test]
fn command_shift_z_does_again_what_command_z_undid() {
    let mut app = editing("a");
    let typed = full(
        Key::Character("b".into()),
        key::Code::KeyB,
        Modifiers::empty(),
        Some("b"),
    );
    let _ = update(&mut app, Msg::Key(typed));
    let _ = press(&mut app, "z", PRIMARY);
    assert_eq!(content(&app), "a");
    let _ = press(&mut app, "z", PRIMARY | Modifiers::SHIFT);
    assert_eq!(content(&app), "ab");
}

#[test]
fn command_delete_asks_to_delete_a_file_as_in_finder() {
    let mut app = app();
    app.layout = Layout::Files;
    app.files.listing = Some(dawsha_files::ExplorerListing {
        files: vec!["a.ts".into()],
        truncated: false,
        repo: false,
        prefix: String::new(),
        ignored: Vec::new(),
        ignored_more: 0,
    });
    app.files.selected = Some("a.ts".into());
    let task = update(&mut app, Msg::Key(named(Named::Backspace, PRIMARY)));
    assert_eq!(task.units(), 1);
}

/// What a text box holds after `press`, with its caret at the end first.
fn in_box(text: &str, press: keyboard::Event) -> (String, (usize, usize)) {
    let look =
        dawsha_desktop::ui::Look::new(dawsha_desktop::theme::palette_of(&Settings::default()));
    let mut held = text_editor::Content::with_text(text);
    held.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
    let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer");
    let mut actions = Vec::new();
    {
        let view = dawsha_desktop::ui::message_box(&look, &held, "box", "", |action| action, 90.0);
        let mut ui =
            UserInterface::build(view, Size::new(400.0, 100.0), Cache::new(), &mut renderer);
        let mut to: Box<dyn Operation<()>> = Box::new(focusable::focus("box".into()));
        ui.operate(&renderer, to.as_mut());
        let _ = ui.update(
            &[iced::Event::Keyboard(press)],
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut Board(None),
            &mut actions,
        );
    }
    for action in actions {
        held.perform(action);
    }
    let at = held.cursor().position;
    (held.text(), (at.line, at.column))
}

#[test]
fn a_text_box_moves_and_deletes_as_every_mac_text_does() {
    let text = "one two\nthree four";
    for (modifiers, left) in [
        (Modifiers::empty(), "one two\nthree fou"),
        (Modifiers::ALT, "one two\nthree "),
        (PRIMARY, "one two\n"),
    ] {
        let (now, _) = in_box(text, named(Named::Backspace, modifiers));
        assert_eq!(now, left, "{modifiers:?}");
    }
    for (key, modifiers, at) in [
        (Named::ArrowLeft, PRIMARY, (1, 0)),
        (Named::ArrowLeft, Modifiers::ALT, (1, 6)),
        (Named::ArrowUp, PRIMARY, (0, 0)),
    ] {
        assert_eq!(in_box(text, named(key, modifiers)).1, at, "{key:?}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_terminal_gets_what_the_shells_of_a_mac_understand() {
    let named = |name, modifiers| {
        bytes_for(&meant(full(
            Key::Named(name),
            key::Code::KeyX,
            modifiers,
            None,
        )))
    };
    let option = Modifiers::ALT;
    assert_eq!(named(Named::ArrowLeft, option), Some(b"\x1bb".to_vec()));
    assert_eq!(named(Named::ArrowRight, option), Some(b"\x1bf".to_vec()));
    assert_eq!(named(Named::Backspace, option), Some(b"\x1b\x7f".to_vec()));
    assert_eq!(named(Named::ArrowLeft, PRIMARY), Some(vec![0x01]));
    assert_eq!(named(Named::ArrowRight, PRIMARY), Some(vec![0x05]));
    assert_eq!(named(Named::Backspace, PRIMARY), Some(vec![0x15]));
    assert_eq!(named(Named::ArrowLeft, PRIMARY | option), None);
    assert_eq!(
        named(Named::ArrowLeft, option | Modifiers::SHIFT),
        Some(b"\x1b[1;4D".to_vec())
    );
}

#[cfg(target_os = "macos")]
#[test]
fn option_types_the_signs_a_layout_keeps_behind_it() {
    let typed = |key: &str, text| {
        let key = Key::Character(key.into());
        bytes_for(&meant(full(
            key,
            key::Code::KeyX,
            Modifiers::ALT,
            Some(text),
        )))
    };
    // German: Option+L is @. On a US layout Option+B is a sign no shell wants, so it stays Meta+B.
    assert_eq!(typed("l", "@"), Some(b"@".to_vec()));
    assert_eq!(typed("b", "\u{222b}"), Some(b"\x1bb".to_vec()));
    assert_eq!(typed("b", "b"), Some(b"\x1bb".to_vec()));
}
