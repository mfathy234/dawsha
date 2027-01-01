//! The palette, the window's shortcuts and the Shortcuts settings, driven by key presses.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::palette::CommandMsg;
use dawsha_desktop::app::shortcut_settings::PALETTE_ID;
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::commands::{self, DEFS};
use dawsha_desktop::input::PRIMARY;
use dawsha_desktop::settings::Settings;
use iced::keyboard::{self, key, key::Named, Key, Location, Modifiers};

const CTRL_SHIFT: Modifiers = PRIMARY.union(Modifiers::SHIFT);

fn app() -> App {
    let mut settings = Settings::default();
    for folder in [r"C:\w\acme-web", r"C:\w\مشروع"] {
        settings.sidebar.add_folder(folder);
    }
    let mut app = App::new(None, String::new(), settings);
    app.settings_file = None;
    app.window = iced::Size::new(1200.0, 800.0);
    for (id, command) in [(1, "claude.exe"), (2, "powershell.exe")] {
        let session = SessionId(id);
        apply(
            &mut app,
            Message::Info {
                session,
                command: command.into(),
            },
        );
        apply(
            &mut app,
            Message::Snapshot(Snapshot {
                session,
                generation: 1,
                seq: 0,
                cols: 20,
                rows: 1,
                lines: vec![String::new()],
                styles: Vec::new(),
                cursor: Cursor { row: 0, col: 0 },
            }),
        );
    }
    app.unsent.clear();
    app
}

fn press(app: &mut App, key: Key, modifiers: Modifiers) {
    let _ = update(
        app,
        Msg::Key(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }),
    );
}

fn letter(app: &mut App, value: &str, modifiers: Modifiers) {
    press(app, Key::Character(value.into()), modifiers);
}

fn named(app: &mut App, value: Named, modifiers: Modifiers) {
    press(app, Key::Named(value), modifiers);
}

fn send(app: &mut App, message: CommandMsg) {
    let _ = update(app, Msg::Commands(message));
}

#[test]
fn ctrl_k_opens_from_every_screen_and_never_reaches_the_shell() {
    for layout in [
        Layout::Grid,
        Layout::Chat,
        Layout::Home,
        Layout::Files,
        Layout::Tools,
        Layout::Http,
        Layout::Databases,
    ] {
        let mut app = app();
        app.layout = layout;
        letter(&mut app, "k", PRIMARY);
        assert!(app.keyboard.palette.is_some(), "{layout:?}");
        letter(&mut app, "a", Modifiers::empty());
        named(&mut app, Named::ArrowDown, Modifiers::empty());
        assert!(app.unsent.is_empty(), "{layout:?}");
    }
}

#[test]
fn the_list_holds_dawsha_1_ids_sessions_and_projects_and_every_row_does_something() {
    let app = app();
    let listed = commands::list(&app);
    let ids: Vec<&str> = listed.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids[0], "session.new");
    for wanted in [
        "session.resume",
        "session:1",
        "session:2",
        "view.home",
        "app.shortcuts",
    ] {
        assert!(ids.contains(&wanted), "{wanted}");
    }
    assert_eq!(
        ids.iter().filter(|id| id.starts_with("project:")).count(),
        6,
        "{ids:?}"
    );
    for command in &listed {
        assert!(!command.run.is_empty(), "{} does nothing", command.id);
    }
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len(), "ids are unique");
}

#[test]
fn default_keys_of_the_commands_are_all_different() {
    let mut seen = std::collections::HashSet::new();
    // As released: one key goes to the board and back, one opens the outline in a terminal and the filter elsewhere,
    // and one replaces in Files and searches sessions elsewhere. The Files commands have their keys only in Files.
    let shared = [
        "view.board",
        "view.sessionSearch",
        "terminal.outline",
        "debug.continue",
    ];
    let elsewhere = |id: &str| shared.contains(&id) || id.starts_with("files.");
    for def in DEFS.iter().filter(|def| !elsewhere(def.id)) {
        for key in commands::default_keys(def) {
            assert!(seen.insert(key), "{} repeats a key", def.id);
        }
    }
}

#[test]
fn recording_saves_a_key_and_asks_about_a_taken_one() {
    let mut app = app();
    app.show_settings = true;
    send(&mut app, CommandMsg::Record("view.home".into()));
    letter(&mut app, "y", Modifiers::empty());
    assert!(app.keyboard.settings.notice.is_some());
    assert!(app.keyboard.settings.recording.is_some());
    letter(&mut app, "e", CTRL_SHIFT);
    assert!(app.settings.keybindings.is_empty(), "Open Files has it");
    assert!(app.keyboard.settings.pending.is_some());
    send(&mut app, CommandMsg::Replace);
    assert_eq!(app.settings.keybindings["view.home"], "Ctrl+Shift+E");
    assert_eq!(app.settings.keybindings["view.files"], "");
    assert!(app.unsent.is_empty());
}

#[test]
fn reset_and_restore_all_bring_the_defaults_back_after_asking() {
    let mut app = app();
    app.show_settings = true;
    send(&mut app, CommandMsg::AskRestore);
    assert!(!app.keyboard.settings.restore_ask, "nothing to restore");
    app.settings.palette_shortcut = "Ctrl+J".into();
    app.settings
        .keybindings
        .insert("view.home".into(), "Ctrl+Shift+Y".into());
    send(&mut app, CommandMsg::Reset(PALETTE_ID.into()));
    assert_eq!(app.settings.palette_shortcut, "Ctrl+K");
    send(&mut app, CommandMsg::AskRestore);
    named(&mut app, Named::Escape, Modifiers::empty());
    assert!(!app.keyboard.settings.restore_ask);
    assert_eq!(app.settings.keybindings.len(), 1);
    send(&mut app, CommandMsg::AskRestore);
    send(&mut app, CommandMsg::ConfirmRestore);
    assert!(app.settings.keybindings.is_empty());
}

#[test]
fn the_pane_menu_takes_the_arrows_and_enter() {
    use dawsha_desktop::app::sidebar::Menu;
    let mut app = app();
    app.sidebar.menu = Some(Menu::Pane(1, 900.0, 100.0));
    for key in [Named::ArrowDown, Named::ArrowDown, Named::ArrowUp] {
        named(&mut app, key, Modifiers::empty());
    }
    assert_eq!(app.pane_menu.cursor, 1);
    named(&mut app, Named::Enter, Modifiers::empty());
    assert!(app.sidebar.menu.is_none(), "Enter ran the marked action");
}
