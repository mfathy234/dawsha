//! The palette, the window's shortcuts and the Shortcuts settings, driven by key presses.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::palette::{CommandMsg, INPUT_ID, LIST_ID};
use dawsha_desktop::app::shortcut_settings::{rows, visible_rows, PALETTE_ID};
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::commands::{self, DEFS};
use dawsha_desktop::settings::{parse, Settings};
use iced::keyboard::{self, key, key::Named, Key, Location, Modifiers};

const CTRL_SHIFT: Modifiers = Modifiers::CTRL.union(Modifiers::SHIFT);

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

fn selected(app: &App) -> usize {
    app.keyboard.palette.as_ref().expect("open").selected
}

fn chosen(app: &App) -> String {
    let palette = app.keyboard.palette.as_ref().expect("open");
    palette.command(palette.selected).expect("a row").id.clone()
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
        letter(&mut app, "k", Modifiers::CTRL);
        assert!(app.keyboard.palette.is_some(), "{layout:?}");
        letter(&mut app, "a", Modifiers::empty());
        named(&mut app, Named::ArrowDown, Modifiers::empty());
        assert!(app.unsent.is_empty(), "{layout:?}");
    }
}

#[test]
fn the_palette_key_and_escape_close_it_and_give_the_editor_back() {
    let mut app = app();
    app.layout = Layout::Files;
    app.files.editor_focus = true;
    letter(&mut app, "p", CTRL_SHIFT);
    assert!(app.keyboard.palette.is_some());
    assert!(!app.files.editor_focus);
    named(&mut app, Named::Escape, Modifiers::empty());
    assert!(app.keyboard.palette.is_none());
    assert!(app.files.editor_focus);
    app.layout = Layout::Grid;
    letter(&mut app, "k", Modifiers::CTRL);
    letter(&mut app, "k", Modifiers::CTRL);
    assert!(app.keyboard.palette.is_none());
}

#[test]
fn the_focused_files_editor_keeps_its_ctrl_k_chords() {
    let mut app = app();
    app.layout = Layout::Files;
    app.files.editor_focus = true;
    letter(&mut app, "k", Modifiers::CTRL);
    assert!(app.keyboard.palette.is_none());
    assert!(app.files.nav_ctrl_k);
}

#[test]
fn arrows_wrap_tab_jumps_groups_and_enter_runs() {
    let mut app = app();
    letter(&mut app, "k", Modifiers::CTRL);
    let count = app.keyboard.palette.as_ref().expect("open").len();
    named(&mut app, Named::ArrowUp, Modifiers::empty());
    assert_eq!(selected(&app), count - 1);
    let scrolled = app.keyboard.palette.as_ref().expect("open").scroll;
    assert!(scrolled > 0.0, "the chosen row is scrolled into view");
    named(&mut app, Named::ArrowDown, Modifiers::empty());
    assert_eq!(selected(&app), 0);
    named(&mut app, Named::Tab, Modifiers::empty());
    assert_eq!(selected(&app), 2, "past the two sessions");
    named(&mut app, Named::Tab, Modifiers::SHIFT);
    assert_eq!(selected(&app), 0);
    send(&mut app, CommandMsg::Query("open home".into()));
    assert_eq!(chosen(&app), "view.home");
    named(&mut app, Named::Enter, Modifiers::empty());
    assert!(app.keyboard.palette.is_none());
    assert_eq!(app.layout, Layout::Home);
    assert_eq!(app.settings.palette_recent, ["view.home"]);
    letter(&mut app, "k", Modifiers::CTRL);
    assert_eq!(chosen(&app), "view.home", "the latest is first");
}

#[test]
fn nothing_matching_leaves_enter_doing_nothing() {
    let mut app = app();
    letter(&mut app, "k", Modifiers::CTRL);
    send(&mut app, CommandMsg::Query("qqqqzz".into()));
    assert!(app.keyboard.palette.as_ref().expect("open").is_empty());
    named(&mut app, Named::Enter, Modifiers::empty());
    assert!(app.keyboard.palette.is_some());
    assert!(app.settings.palette_recent.is_empty());
}

#[test]
fn a_row_whose_session_has_gone_runs_nothing() {
    let mut app = app();
    app.layout = Layout::Home;
    letter(&mut app, "k", Modifiers::CTRL);
    app.panes.clear();
    named(&mut app, Named::Enter, Modifiers::empty());
    assert_eq!(app.layout, Layout::Home);
}

#[test]
fn the_list_holds_electron_ids_sessions_and_projects_and_every_row_does_something() {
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
    // and one replaces in Files and searches sessions elsewhere.
    let shared = [
        "view.board",
        "view.sessionSearch",
        "terminal.outline",
        "debug.continue",
    ];
    for def in DEFS.iter().filter(|def| !shared.contains(&def.id)) {
        for key in commands::default_keys(def) {
            assert!(seen.insert(key), "{} repeats a key", def.id);
        }
    }
}

#[test]
fn a_users_key_works_and_the_old_one_stops() {
    let mut app = app();
    app.settings
        .keybindings
        .insert("view.home".into(), "Ctrl+Shift+Y".into());
    letter(&mut app, "y", CTRL_SHIFT);
    assert_eq!(app.layout, Layout::Home);
    assert!(app.unsent.is_empty());
    app.layout = Layout::Grid;
    app.settings
        .keybindings
        .insert("view.files".into(), String::new());
    letter(&mut app, "e", CTRL_SHIFT);
    assert_eq!(app.layout, Layout::Grid);
}

#[test]
fn the_saved_names_are_electrons() {
    let (settings, _) = parse(
        r#"{"paletteShortcut":"ctrl+j","keybindings":{"view.home":"ctrl+shift+y","x":"nonsense"}}"#,
    );
    assert_eq!(settings.palette_shortcut, "Ctrl+J");
    assert_eq!(settings.keybindings.len(), 1);
    assert_eq!(settings.keybindings["view.home"], "Ctrl+Shift+Y");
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
fn keeping_the_old_shortcut_reserved_keys_and_escape_change_nothing() {
    let mut app = app();
    app.show_settings = true;
    send(&mut app, CommandMsg::Record("view.home".into()));
    letter(&mut app, "k", Modifiers::CTRL);
    assert!(app.keyboard.palette.is_none(), "recorded, not opened");
    assert!(app.keyboard.settings.pending.is_some());
    send(&mut app, CommandMsg::Replace);
    send(&mut app, CommandMsg::KeepOld);
    send(&mut app, CommandMsg::Record("view.home".into()));
    named(&mut app, Named::Escape, Modifiers::empty());
    assert!(app.keyboard.settings.recording.is_none());
    assert!(app.show_settings);
    assert!(app.settings.keybindings.is_empty());
}

#[test]
fn backspace_removes_a_key_but_the_palette_keeps_one() {
    let mut app = app();
    app.show_settings = true;
    send(&mut app, CommandMsg::Record("view.files".into()));
    named(&mut app, Named::Backspace, Modifiers::empty());
    assert_eq!(app.settings.keybindings["view.files"], "");
    send(&mut app, CommandMsg::Record(PALETTE_ID.into()));
    named(&mut app, Named::Delete, Modifiers::empty());
    assert_eq!(app.settings.palette_shortcut, "Ctrl+K");
    assert!(app.keyboard.settings.notice.is_some());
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
fn settings_rows_are_grouped_keyed_first_and_searchable() {
    let mut app = app();
    let all = rows(&app);
    assert_eq!(all.len(), DEFS.len() + 1);
    assert_eq!(all[0].group, "General");
    send(&mut app, CommandMsg::Search("ctrl+shift+e".into()));
    let found = visible_rows(&app);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "view.files");
}

#[test]
fn the_sheet_opens_from_its_key_and_escape_closes_it() {
    let mut app = app();
    letter(&mut app, "/", Modifiers::CTRL);
    assert_eq!(app.keyboard.sheet.as_deref(), Some(""));
    named(&mut app, Named::Escape, Modifiers::empty());
    assert!(app.keyboard.sheet.is_none());
    assert!(app.unsent.is_empty());
    assert_ne!(INPUT_ID, LIST_ID);
}
