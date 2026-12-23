use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::file_drop::{drop_paste_text, path_for_file, quote_shell, ShellSyntax};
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
        [Message::PasteText { session: SessionId(31), text }] if *text == expected
    ));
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
