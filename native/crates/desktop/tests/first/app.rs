//! The window's behaviour without a window: messages in, state and supervisor messages out.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::message::TerminalEventData;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, confirm_name, update, App, Msg};
use dawsha_desktop::settings::Settings;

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
fn directory_events_change_only_shell_pane_folders() {
    let mut app = app_with(&[(8, "powershell.exe"), (9, "claude.exe")]);
    for session in [SessionId(8), SessionId(9)] {
        let _ = apply(
            &mut app,
            Message::Started {
                session,
                pid: 12,
                started_at: 1,
                cwd: "C:\\Start".into(),
            },
        );
    }
    for session in [SessionId(8), SessionId(9)] {
        let _ = apply(
            &mut app,
            Message::TerminalEvent {
                session,
                event: TerminalEventData::Directory("C:\\Work\\Project".into()),
            },
        );
    }
    assert_eq!(
        app.panes[0]
            .launch
            .as_ref()
            .map(|launch| launch.cwd.as_str()),
        Some("C:\\Work\\Project")
    );
    assert_eq!(
        app.panes[1]
            .launch
            .as_ref()
            .map(|launch| launch.cwd.as_str()),
        Some("C:\\Start")
    );
}

/// An app with one saved request, opened the way a click in the tree opens it.
fn app_with_an_open_request() -> App {
    let mut app = app_with(&[]);
    let request = serde_json::json!({
        "name": "List orders",
        "method": "GET",
        "url": "https://example.test",
    });
    app.http.workspace = Some(serde_json::json!({
        "collections": [{"id": "collection-1", "requests": {"request-7": request}}]
    }));
    let _ = update(
        &mut app,
        Msg::Http(
            dawsha_desktop::app::http::HttpMsg::SelectRequestInCollection(
                "collection-1".into(),
                "request-7".into(),
            ),
        ),
    );
    app
}

#[test]
fn quit_names_an_unsaved_change_and_lists_running_work_apart() {
    let mut app = app_with_an_open_request();
    let _ = update(
        &mut app,
        Msg::Http(dawsha_desktop::app::http::HttpMsg::SetRequestMethod(
            "POST".into(),
        )),
    );
    app.http.sending = true;
    app.files.scm.commit_message = "unfinished commit".into();
    let _ = update(&mut app, Msg::Quit);
    assert_eq!(
        app.confirm_quit,
        Some(vec![
            "Commit message".to_string(),
            "HTTP request List orders".to_string(),
        ])
    );
    assert_eq!(app.quit_stops, ["HTTP request in progress"]);
}

#[test]
fn long_shell_notice_matches_dawsha_1_duration_visibility_and_setting_rules() {
    let mut app = app_with(&[(8, "pwsh.exe")]);
    app.layout = dawsha_desktop::app::Layout::Grid;
    app.window_focused = false;
    assert!(dawsha_desktop::app::should_notify_terminal_command(
        &app,
        SessionId(8),
        30_000
    ));
    assert!(!dawsha_desktop::app::should_notify_terminal_command(
        &app,
        SessionId(8),
        29_999
    ));
    app.window_focused = true;
    assert!(!dawsha_desktop::app::should_notify_terminal_command(
        &app,
        SessionId(8),
        40_000
    ));
    app.window_focused = false;
    app.settings.notify_long_commands = false;
    assert!(!dawsha_desktop::app::should_notify_terminal_command(
        &app,
        SessionId(8),
        40_000
    ));
}

const BOXED: &str = "────────────\n Bash command\n Test\n╌╌╌╌╌╌╌╌╌╌\nnpm test\n╌╌╌╌╌╌╌╌╌╌\nDo you want to proceed?\n1. Yes\n2. No";

#[test]
fn toast_approval_only_answers_the_same_visible_prompt() {
    let prompt = BOXED;
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.panes[0].snapshot.lines = prompt.split('\n').map(Into::into).collect();
    let _ = update(
        &mut app,
        Msg::NotifyActivated(dawsha_desktop::notify_toast::Activation {
            session: 1,
            answer: Some(true),
            prompt: Some(prompt.into()),
        }),
    );
    assert!(matches!(app.unsent.last(), Some(Message::Input { bytes, .. }) if bytes == b"\r"));

    app.unsent.clear();
    app.panes[0].snapshot.lines = vec!["A different prompt".into()];
    let _ = update(
        &mut app,
        Msg::NotifyActivated(dawsha_desktop::notify_toast::Activation {
            session: 1,
            answer: Some(true),
            prompt: Some(prompt.into()),
        }),
    );
    assert!(
        app.unsent.is_empty(),
        "a stale notification cannot answer a replacement prompt"
    );
}

#[test]
fn browser_requests_reject_non_web_urls_without_starting_a_process() {
    let mut app = app_with(&[(1, "powershell.exe")]);
    let _ = update(&mut app, Msg::OpenExternal("file:///C:/private.txt".into()));
    assert_eq!(
        app.status,
        "Only HTTP and HTTPS links can be opened in the browser."
    );

    app.status.clear();
    let _ = update(&mut app, Msg::OpenExternal("https://example.com/".into()));
    assert!(
        app.status.is_empty(),
        "a valid URL is queued for the browser"
    );
}

#[test]
fn settings_import_preview_requires_an_apply_message() {
    let mut app = app_with(&[]);
    let expected = Settings {
        theme: dawsha_desktop::settings::Theme::Midnight,
        ..Settings::default()
    };
    let preview = dawsha_desktop::settings_transfer::ImportPreview {
        path: std::env::temp_dir().join(format!("dawsha-import-{}.json", std::process::id())),
        settings: expected.clone(),
        base: Box::new(Settings::default()),
        provided: vec!["theme".into()],
        changed: vec!["theme".into()],
        lines: vec!["Theme: Dawsha → Midnight".into()],
        replacing: None,
    };
    let _ = update(&mut app, Msg::SettingsImported(Ok(Some(Box::new(preview)))));
    assert_eq!(app.settings, Settings::default());
    assert!(app.settings_import.is_some());

    let _ = update(&mut app, Msg::ApplySettingsImport);
    assert_eq!(app.settings, expected);
    assert!(app.settings_import.is_none());
}

#[test]
fn applying_an_import_preserves_settings_changed_after_the_preview_opened() {
    let mut app = app_with(&[]);
    let preview = dawsha_desktop::settings_transfer::ImportPreview {
        path: std::env::temp_dir().join(format!("dawsha-import-late-{}.json", std::process::id())),
        settings: Settings {
            theme: dawsha_desktop::settings::Theme::Midnight,
            ..Settings::default()
        },
        base: Box::new(Settings::default()),
        provided: vec!["theme".into()],
        changed: vec!["theme".into()],
        lines: vec!["Theme: Dawsha → Midnight".into()],
        replacing: None,
    };
    let _ = update(&mut app, Msg::SettingsImported(Ok(Some(Box::new(preview)))));
    app.settings.theme = dawsha_desktop::settings::Theme::Fog;

    let _ = update(&mut app, Msg::ApplySettingsImport);

    assert_eq!(app.settings.theme, dawsha_desktop::settings::Theme::Fog);
}

#[test]
fn closing_the_window_names_unsaved_files_and_waits_for_a_choice() {
    let mut app = app_with(&[(1, "powershell.exe")]);
    let mut document =
        dawsha_desktop::app::files::editor::EditorDocument::from_bytes(b"original", "src/draft.rs")
            .expect("test document loads");
    document
        .editor
        .insert_text("changed")
        .expect("test edit applies");
    app.files.editors.insert(document.path.clone(), document);
    let main = iced::window::Id::unique();
    app.main_window = Some(main);

    let _ = update(
        &mut app,
        Msg::Window(main, iced::window::Event::CloseRequested),
    );
    assert_eq!(app.confirm_quit, Some(vec!["src/draft.rs".into()]));

    let _ = update(&mut app, Msg::CancelQuit);
    assert!(app.confirm_quit.is_none(), "cancel keeps the window open");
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

/// A message rebuilds and redraws every window, so only a move that shows or tells something may send one.
#[test]
fn moving_over_a_terminal_sends_nothing_until_it_matters() {
    let mut app = app_with(&[(1, "powershell.exe")]);
    let at = |col: f32| iced::Point::new(8.0 + col * 8.4 + 1.0, 9.0);
    assert!(app.pointer_over(0, at(3.0)).is_none());
    assert!(app.pointer_over(0, at(6.0)).is_none());
    assert_eq!(app.hovered_cell().map(|(_, cell)| cell.col), Some(6));
    let _ = update(&mut app, Msg::Press(0));
    assert!(app.pointer_over(0, at(9.0)).is_some());
}

#[test]
fn an_animation_draws_at_the_pace_of_a_fast_screen() {
    use iced::window::RedrawRequest::{At, NextFrame, Wait};
    let now = std::time::Instant::now();
    let soon = now + std::time::Duration::from_millis(4);
    let late = now + std::time::Duration::from_millis(66);
    let mut pace = dawsha_desktop::ui::Pace::default();
    assert_eq!(pace.answer(NextFrame, now), NextFrame);
    assert_eq!(pace.answer(At(soon), now), At(soon));
    assert_eq!(pace.answer(At(late), now), At(soon));
    assert_eq!(pace.answer(Wait, now), Wait);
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
fn a_chosen_folder_is_remembered_and_used_for_new_sessions() {
    let dir = std::env::temp_dir();
    let dir = dir.display().to_string();
    let mut app = app_with(&[]);
    let _ = update(
        &mut app,
        Msg::UseFolder(format!("{dir}{}", std::path::MAIN_SEPARATOR)),
    );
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
    let shell = if cfg!(windows) {
        "C:\\Windows\\System32\\cmd.exe"
    } else {
        "/bin/sh"
    };
    assert!(is_program(std::path::Path::new(shell)));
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
fn a_finished_session_stays_done_until_it_is_on_screen_or_reviewed() {
    use dawsha_desktop::app::{sidebar, Layout};
    use dawsha_desktop::frame::model::State;
    use dawsha_status::rules::RuleState;

    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    let look = |app: &mut App| {
        sidebar::time_states(app, std::time::Instant::now());
        app.sidebar.clocks[&1].state
    };
    app.window_focused = true;
    app.layout = Layout::Board;
    app.panes[0].activity = Some(RuleState::Working);
    assert_eq!(look(&mut app), State::Working);
    app.panes[0].activity = Some(RuleState::Idle);
    assert_eq!(look(&mut app), State::Done);
    assert_eq!(look(&mut app), State::Done);

    sidebar::mark_seen(&mut app, 1);
    assert_eq!(look(&mut app), State::Idle);
    assert_eq!(look(&mut app), State::Idle);

    app.panes[0].activity = Some(RuleState::Working);
    look(&mut app);
    app.panes[0].activity = Some(RuleState::Idle);
    assert_eq!(look(&mut app), State::Done);
    app.layout = Layout::Grid;
    assert_eq!(look(&mut app), State::Idle);
}
