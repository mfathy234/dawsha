//! The window's behaviour without a window: messages in, state and supervisor messages out.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, confirm_name, update, App, Msg};
use dawsha_desktop::pane::Kind;
use dawsha_desktop::settings::Settings;
use iced::mouse::ScrollDelta;

fn snap(id: u64, lines: &[&str]) -> Snapshot {
    Snapshot {
        session: SessionId(id),
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 4,
        lines: lines
            .iter()
            .map(|l| l.to_string())
            .chain(std::iter::repeat(String::new()))
            .take(4)
            .collect(),
        styles: vec![],
        cursor: Cursor { row: 0, col: 0 },
    }
}

fn app_with(sessions: &[(u64, &str)]) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    for (id, command) in sessions {
        apply(
            &mut app,
            Message::Info {
                session: SessionId(*id),
                command: command.to_string(),
            },
        );
        apply(
            &mut app,
            Message::Snapshot(snap(*id, &["hello world", "second line"])),
        );
    }
    app.unsent.clear();
    app
}

#[test]
fn panes_take_kind_and_name_from_the_command() {
    let app = app_with(&[(1, "cmd.exe /k claude"), (2, "powershell.exe")]);
    assert_eq!(app.panes[0].kind, Kind::Claude);
    assert_eq!(app.panes[1].kind, Kind::Shell);
    assert_eq!(app.focused, 1, "a new pane takes focus");
}

#[test]
fn closing_a_running_session_asks_first_and_names_it() {
    let mut app = app_with(&[(1, "cmd.exe /k claude"), (2, "cmd.exe /k claude")]);
    dawsha_desktop::pane::name_panes(&mut app.panes);
    let _ = update(&mut app, Msg::AskClose(1));
    assert_eq!(confirm_name(&app).as_deref(), Some("Claude Code 2"));
    assert!(
        app.unsent.is_empty(),
        "nothing is killed before the user confirms"
    );
    assert_eq!(app.panes.len(), 2);

    let _ = update(&mut app, Msg::CancelClose);
    assert!(app.confirm_close.is_none());
    assert!(app.unsent.is_empty(), "cancel is a no-op");

    let _ = update(&mut app, Msg::AskClose(1));
    let _ = update(&mut app, Msg::ConfirmClose);
    assert!(app.unsent.contains(&Message::Kill {
        session: SessionId(2)
    }));
    assert_eq!(app.panes.len(), 1);
    assert_eq!(app.panes[0].snapshot.session, SessionId(1));
}

#[test]
fn closing_an_ended_session_needs_no_confirmation() {
    let mut app = app_with(&[(1, "powershell.exe")]);
    apply(
        &mut app,
        Message::Exit {
            session: SessionId(1),
            code: Some(0),
        },
    );
    let _ = update(&mut app, Msg::AskClose(0));
    assert!(app.confirm_close.is_none());
    assert!(app.panes.is_empty());
    assert!(
        app.unsent.is_empty(),
        "an ended program is not killed again"
    );
}

#[test]
fn confirmation_can_be_turned_off() {
    let mut app = app_with(&[(1, "powershell.exe")]);
    app.settings.confirm_close = false;
    let _ = update(&mut app, Msg::AskClose(0));
    assert!(app.confirm_close.is_none());
    assert_eq!(
        app.unsent,
        vec![Message::Kill {
            session: SessionId(1)
        }]
    );
}

#[test]
fn the_wheel_scrolls_the_pane_under_the_mouse() {
    let mut app = app_with(&[(1, "powershell.exe"), (2, "powershell.exe")]);
    let _ = update(
        &mut app,
        Msg::Wheel(0, ScrollDelta::Lines { x: 0.0, y: 1.0 }),
    );
    assert_eq!(app.focused, 0);
    assert_eq!(
        app.unsent,
        vec![Message::Scroll {
            session: SessionId(1),
            lines: 3
        }]
    );
    apply(
        &mut app,
        Message::Scrolled {
            session: SessionId(1),
            offset: 3,
        },
    );
    assert_eq!(app.panes[0].offset, 3);
}

#[test]
fn selection_copies_reading_order_text() {
    let mut app = app_with(&[(1, "powershell.exe")]);
    let _ = update(
        &mut app,
        Msg::Hover(0, iced::Point::new(8.0 + 6.0 * 8.4 + 1.0, 9.0)),
    );
    let _ = update(&mut app, Msg::DoubleClick(0));
    let selection = app.panes[0]
        .selection
        .expect("double click selects the word");
    assert_eq!(selection.text(&app.panes[0].reading_lines()), "world");
}

#[test]
fn settings_changes_are_clamped_and_saved() {
    let file = std::env::temp_dir().join(format!(
        "dawsha-native-settings-{}.json",
        std::process::id()
    ));
    let mut app = app_with(&[]);
    app.settings_file = Some(file.clone());
    let _ = update(&mut app, Msg::FontSize(99.0));
    assert_eq!(app.settings.font_size, 32.0);
    let saved = std::fs::read_to_string(&file).expect("settings saved");
    let _ = std::fs::remove_file(&file);
    let (read_back, warnings) = dawsha_desktop::settings::parse(&saved);
    assert!(warnings.is_empty());
    assert_eq!(read_back, app.settings);
}

#[test]
fn autostart_names_map_to_launchers() {
    use dawsha_desktop::app::autostart;
    let starts: Vec<usize> = autostart("shell, Claude,agy,nope,")
        .into_iter()
        .map(|m| match m {
            Msg::Start(i) => i,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(starts, vec![0, 1, 3]);
}

#[test]
fn focus_layout_shows_one_pane_and_cycling_moves_it() {
    use dawsha_desktop::app::Layout;
    let mut app = app_with(&[
        (1, "powershell.exe"),
        (2, "powershell.exe"),
        (3, "powershell.exe"),
    ]);
    assert_eq!(app.visible().len(), 3);
    let _ = update(&mut app, Msg::SetLayout(Layout::Focus));
    let shown = app.visible();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].0, app.focused);
    assert_eq!(
        shown[0].1,
        app.grid_area(),
        "the focused pane fills the area"
    );
    assert!(app.unsent.iter().any(|m| matches!(
        m,
        Message::Resize {
            session: SessionId(3),
            ..
        }
    )));
    assert!(
        !app.unsent.iter().any(|m| matches!(
            m,
            Message::Resize {
                session: SessionId(1),
                ..
            }
        )),
        "hidden panes are not resized"
    );

    let _ = update(&mut app, Msg::Cycle(true));
    assert_eq!(app.focused, 0, "wraps from the last to the first");
    let _ = update(&mut app, Msg::Cycle(false));
    assert_eq!(app.focused, 2);
    assert_eq!(app.visible()[0].0, 2);
}

#[test]
fn a_chosen_folder_is_remembered_and_used_for_new_sessions() {
    let dir = std::env::temp_dir();
    let dir = dir.display().to_string();
    let mut app = app_with(&[]);
    let _ = update(&mut app, Msg::UseFolder(format!("{dir}\\")));
    let clean = dawsha_desktop::recent::clean(&dir).expect("temp dir");
    assert_eq!(app.settings.folder.as_deref(), Some(clean.as_str()));
    assert_eq!(app.settings.recent_folders, vec![clean.clone()]);
    let _ = update(&mut app, Msg::Start(0));
    assert!(app
        .unsent
        .iter()
        .any(|m| matches!(m, Message::Spawn { cwd, .. } if *cwd == clean)));

    let _ = update(&mut app, Msg::UseFolder("C:\\no\\such\\folder".into()));
    assert_eq!(
        app.settings.folder.as_deref(),
        Some(clean.as_str()),
        "a missing folder is not used"
    );
    assert!(app.status.contains("does not exist"));
}

#[test]
fn store_placeholders_are_not_programs() {
    use dawsha_desktop::app::is_program;
    let dir = std::env::temp_dir().join(format!("dawsha-prog-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let empty = dir.join("pwsh.exe");
    std::fs::write(&empty, b"").expect("write");
    assert!(
        !is_program(&empty),
        "an empty placeholder cannot be started"
    );
    assert!(!is_program(&dir.join("missing.exe")));
    assert!(is_program(std::path::Path::new(
        "C:\\Windows\\System32\\cmd.exe"
    )));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bridge_changes_wait_for_confirmation() {
    use dawsha_desktop::bridge::BridgeAction;
    let mut app = app_with(&[]);
    let _ = update(&mut app, Msg::AskBridge(BridgeAction::Install));
    assert_eq!(app.confirm_bridge, Some(BridgeAction::Install));
    let _ = update(&mut app, Msg::CancelBridge);
    assert_eq!(app.confirm_bridge, None, "cancel changes nothing");
}

#[test]
fn layouts_are_found_by_name_for_demos() {
    use dawsha_desktop::app::Layout;
    assert_eq!(Layout::from_name("Home"), Some(Layout::Home));
    assert_eq!(Layout::from_name(" delivery "), Some(Layout::Delivery));
    assert_eq!(Layout::from_name("TOOLS"), Some(Layout::Tools));
    assert_eq!(Layout::from_name("nope"), None);
}

#[test]
fn tools_layout_switches_without_creating_terminal_panes() {
    use dawsha_desktop::app::Layout;
    let mut app = app_with(&[]);

    let _ = update(&mut app, Msg::SetLayout(Layout::Tools));

    assert_eq!(app.layout, Layout::Tools);
    assert!(app.panes.is_empty());
}

#[test]
fn pip_floats_over_the_terminals_only() {
    use dawsha_desktop::app::Layout;
    use dawsha_desktop::view::pip_floats;
    assert!(pip_floats(Layout::Grid));
    assert!(pip_floats(Layout::Focus));
    for layout in [
        Layout::Home,
        Layout::Missions,
        Layout::Services,
        Layout::Delivery,
        Layout::Chat,
    ] {
        assert!(!pip_floats(layout));
    }
}

#[test]
fn the_bundled_app_icon_decodes() {
    let (pixels, width, height) = dawsha_desktop::app_icon::rgba().expect("icon decodes");
    assert!(width >= 256 && height >= 256);
    assert_eq!(pixels.len(), (width * height * 4) as usize);
    assert!(dawsha_desktop::app_icon::window_icon().is_some());
}
