use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::file_drop::{path_for_file, quote_shell, ShellSyntax};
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

    let _task = app::update(&mut app, Msg::DropFile(dropped.clone()));

    let expected = format!(
        "\"{}\" ",
        dropped.canonicalize().expect("file exists").display()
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

    let _task = app::update(&mut app, Msg::DropFile(dropped.clone()));

    assert_eq!(
        app.chat.draft,
        format!(
            "\"{}\" ",
            dropped.canonicalize().expect("file exists").display()
        )
    );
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
fn a_drop_gesture_accepts_at_most_twenty_files() {
    let root = temp_root();
    let dropped = root.join("one.txt");
    std::fs::write(&dropped, "text").expect("temp file should be writable");
    let mut app = App::new(None, String::new(), Settings::default());
    app.panes.push(pane(33, Kind::Shell, &root));

    for _ in 0..21 {
        let _task = app::update(&mut app, Msg::DropFile(dropped.clone()));
    }

    assert_eq!(app.dropped_file_count, 20);
    assert_eq!(app.unsent.len(), 20);
}
