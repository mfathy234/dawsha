use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::file_drop::{
    drop_paste_text, drop_paste_text_for_paths, path_for_file, quote_shell, ShellSyntax,
};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::Settings;

fn temp_root() -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-drop-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    root
}

fn pane(id: u64, kind: Kind, folder: &std::path::Path) -> Pane {
    let mut pane = Pane::new(
        Snapshot {
            session: SessionId(id),
            generation: 1,
            seq: 0,
            cols: 20,
            rows: 2,
            lines: vec![String::new(), String::new()],
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        },
        kind,
    );
    pane.launch = Some(dawsha_supervisor::pane_env::Launch {
        pid: 1,
        started_at: 1,
        cwd: folder.to_string_lossy().into_owned(),
    });
    pane
}

#[test]
fn a_native_drop_into_a_shell_pane_inserts_a_confined_quoted_path() {
    let root = temp_root();
    let dropped = root.join("ملف with space.txt");
    std::fs::write(&dropped, "text").expect("temp file should be writable");
    let settings = Settings {
        shell: Some("cmd.exe".into()),
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    app.panes.push(pane(31, Kind::Shell, &root));

    let expected = drop_paste_text(&[dropped], true, ShellSyntax::Cmd)
        .expect("dropped file should resolve in the background");
    app.drop_request_number = 1;
    let _ = app::update(
        &mut app,
        Msg::DropPasted {
            number: 1,
            session: SessionId(31),
            pane: 0,
            chat: false,
            result: Ok(expected.clone()),
        },
    );
    assert!(matches!(
        app.unsent.as_slice(),
        [Message::Input { session: SessionId(31), bytes }] if bytes == expected.as_bytes()
    ));
}

#[test]
fn a_native_drop_into_chat_inserts_the_quoted_path_in_the_composer() {
    let root = temp_root();
    let dropped = root.join("file name.txt");
    std::fs::write(&dropped, "text").expect("temp file should be writable");
    let mut app = App::new(None, String::new(), Settings::default());
    app.panes.push(pane(32, Kind::Codex, &root));
    app.chat.start(SessionId(32), Kind::Codex);
    app.layout = Layout::Chat;

    let expected = drop_paste_text(&[dropped], false, ShellSyntax::PowerShell)
        .expect("dropped file should resolve in the background");
    app.drop_request_number = 1;
    let _ = app::update(
        &mut app,
        Msg::DropPasted {
            number: 1,
            session: SessionId(32),
            pane: 0,
            chat: true,
            result: Ok(expected.clone()),
        },
    );
    assert_eq!(app.chat.draft, expected);
}

#[test]
fn a_drop_accepts_a_file_and_folder_outside_the_project() {
    let project = temp_root().join("project");
    let outside = temp_root().join("outside");
    std::fs::create_dir_all(&project).expect("project creates");
    std::fs::create_dir_all(outside.join("folder")).expect("outside folder creates");
    let file = outside.join("image with space.png");
    std::fs::write(&file, b"image").expect("outside file writes");
    let result = drop_paste_text(
        &[file, outside.join("folder")],
        true,
        ShellSyntax::PowerShell,
    )
    .expect("outside files and folders should be accepted");
    assert!(result.contains("image with space.png"));
    assert!(result.contains("\\outside\\folder"));
    assert!(project.is_dir());
}

#[test]
fn drop_paths_are_confined_and_shell_quote_rules_match_each_shell() {
    assert_eq!(
        quote_shell("C:\\work\\plain.txt", ShellSyntax::PowerShell),
        "C:\\work\\plain.txt"
    );
    assert_eq!(quote_shell("a b.txt", ShellSyntax::Cmd), "\"a b.txt\"");
    assert_eq!(quote_shell("a'b.txt", ShellSyntax::Posix), "'a'\\''b.txt'");
    let root = temp_root();
    let outside = root
        .parent()
        .map_or_else(|| root.clone(), std::path::Path::to_path_buf)
        .join("dawsha-drop-outside.txt");
    std::fs::write(&outside, "private").expect("temp file should be writable");

    let result = path_for_file(&root, &outside, false, ShellSyntax::PowerShell);

    assert!(result.is_err());
}

#[test]
fn grouped_drop_text_matches_electron_for_agent_shell_and_empty_paths() {
    assert_eq!(
        drop_paste_text_for_paths(
            &["C:\\a\\one.txt".into(), "C:\\my docs\\two.txt".into()],
            false,
            ShellSyntax::PowerShell,
        ),
        "C:\\a\\one.txt \"C:\\my docs\\two.txt\" "
    );
    assert_eq!(
        drop_paste_text_for_paths(&[String::new(), "x".into()], true, ShellSyntax::PowerShell),
        "x "
    );
    assert_eq!(
        drop_paste_text_for_paths(&["a b".into()], true, ShellSyntax::Posix),
        "'a b' "
    );
}

#[test]
fn each_drop_gesture_accepts_twenty_files_and_a_later_gesture_is_accepted() {
    let many = (0..21).map(|_| "x".to_string()).collect::<Vec<_>>();
    assert_eq!(
        drop_paste_text_for_paths(&many, true, ShellSyntax::Posix),
        "x ".repeat(20)
    );
    assert_eq!(
        drop_paste_text_for_paths(&["later".into()], true, ShellSyntax::Posix),
        "later "
    );
}

#[test]
fn native_hover_paths_group_one_gesture_and_reset_the_limit_for_the_next() {
    let mut app = App::new(None, String::new(), Settings::default());
    let id = iced::window::Id::unique();
    app.main_window = Some(id);
    let first = std::path::PathBuf::from("C:\\one.txt");
    let second = std::path::PathBuf::from("C:\\two.txt");

    let _ = app::update(
        &mut app,
        Msg::Window(id, iced::window::Event::FileHovered(first.clone())),
    );
    let _ = app::update(
        &mut app,
        Msg::Window(id, iced::window::Event::FileHovered(second)),
    );
    let _ = app::update(
        &mut app,
        Msg::Window(id, iced::window::Event::FileDropped(first)),
    );
    assert_eq!(app.dropped_file_count, 2);
    assert!(app.drop_gesture_done);

    let _ = app::update(
        &mut app,
        Msg::Window(
            id,
            iced::window::Event::FileHovered(std::path::PathBuf::from("C:\\later.txt")),
        ),
    );
    assert_eq!(app.dropped_file_count, 0);
    assert!(!app.drop_gesture_done);
}

#[test]
fn delayed_drop_answers_ignore_newer_requests_and_focus_the_target_session() {
    let root = temp_root();
    let mut app = App::new(None, String::new(), Settings::default());
    app.panes.push(pane(35, Kind::Shell, &root));
    app.panes.push(pane(36, Kind::Shell, &root));
    app.drop_request_number = 2;

    app.focused = 1;
    let _ = app::update(
        &mut app,
        Msg::DropPasted {
            number: 1,
            session: SessionId(35),
            pane: 0,
            chat: false,
            result: Ok("stale.txt ".into()),
        },
    );
    assert!(app.unsent.is_empty());

    let _ = app::update(
        &mut app,
        Msg::DropPasted {
            number: 2,
            session: SessionId(35),
            pane: 1,
            chat: false,
            result: Ok("late.txt ".into()),
        },
    );
    assert_eq!(app.focused, 0);
    assert_eq!(app.unsent.len(), 1);
}

#[test]
fn a_drop_for_a_session_that_closed_reports_why_it_could_not_be_delivered() {
    let root = temp_root();
    let mut app = App::new(None, String::new(), Settings::default());
    app.panes.push(pane(37, Kind::Shell, &root));
    app.drop_request_number = 1;

    let _task = app::update(
        &mut app,
        Msg::DropPasted {
            number: 1,
            session: SessionId(999),
            pane: 0,
            chat: false,
            result: Ok("file.txt ".into()),
        },
    );

    assert_eq!(app.unsent.len(), 0);
    assert_eq!(
        app.status,
        "The session for this drop is no longer available."
    );
}
