//! The window's behaviour without a window: messages in, state and supervisor messages out.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::message::TerminalEventData;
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
fn shell_completion_message_keeps_exact_command_folder_and_session() {
    let mut app = app_with(&[(8, "bash")]);
    let event = Message::TerminalEvent {
        session: SessionId(8),
        event: TerminalEventData::CommandFinished {
            exit_code: 3,
            duration_ms: 45_000,
            command: "printf 'مرحبا'".into(),
            folder: "C:\\Projects\\app".into(),
        },
    };
    let _ = apply(&mut app, event);
    let finished = app
        .finished_commands
        .first()
        .expect("window received command");
    assert_eq!(finished.session, SessionId(8));
    assert_eq!(finished.command, "printf 'مرحبا'");
    assert_eq!(finished.folder, "C:\\Projects\\app");
    assert_eq!(finished.exit_code, 3);
    assert_eq!(finished.duration_ms, 45_000);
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
fn a_request_that_was_only_opened_is_not_unsaved() {
    let mut app = app_with_an_open_request();
    let _ = update(&mut app, Msg::Quit);
    assert_eq!(app.confirm_quit, None);
}

#[test]
fn ending_a_session_clears_its_taskbar_progress() {
    let mut app = app_with(&[(8, "powershell.exe")]);
    app.terminal_progress.insert(SessionId(8), (1, 64));
    let _ = apply(
        &mut app,
        Message::Exit {
            session: SessionId(8),
            code: Some(0),
        },
    );
    assert!(!app.terminal_progress.contains_key(&SessionId(8)));
}

#[test]
fn long_shell_notice_matches_electron_duration_visibility_and_setting_rules() {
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

#[test]
fn ctrl_alt_m_toggles_the_mini_window() {
    use iced::keyboard::{Event, Key, Modifiers};

    let mut app = app_with(&[(1, "powershell.exe")]);
    let press = || {
        Msg::Key(Event::KeyPressed {
            key: Key::Character("m".into()),
            modified_key: Key::Character("m".into()),
            physical_key: iced::keyboard::key::Physical::Unidentified(
                iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers: Modifiers::CTRL | Modifiers::ALT,
            text: Some("m".into()),
            repeat: false,
        })
    };

    let _ = update(&mut app, press());
    assert!(app.mini_window.is_some(), "Ctrl+Alt+M opens Mini");
    let _ = update(&mut app, press());
    assert!(app.mini_window.is_none(), "Ctrl+Alt+M closes Mini");
}

#[test]
fn view_menu_exposes_mini_and_closes_after_opening_it() {
    let mut app = app_with(&[(1, "powershell.exe")]);
    let _ = update(&mut app, Msg::ToggleViewMenu);
    assert!(app.show_view_menu);
    let _ = update(&mut app, Msg::ToggleMini);
    assert!(app.mini_window.is_some());
    assert!(!app.show_view_menu);
}

#[test]
fn mini_hide_only_lasts_for_the_current_supervisor_run() {
    let mut app = app_with(&[(7, "powershell.exe")]);
    let _ = update(&mut app, Msg::MiniHide(0));
    assert!(app.mini_hidden.contains(&7));
    assert!(dawsha_desktop::mini::visible_rows(&app.panes, &app.mini_hidden).is_empty());

    let _ = update(&mut app, Msg::MiniUnhide);
    assert!(app.mini_hidden.is_empty());
    assert_eq!(
        dawsha_desktop::mini::visible_rows(&app.panes, &app.mini_hidden).len(),
        1
    );

    let restarted = app_with(&[(7, "powershell.exe")]);
    assert!(restarted.mini_hidden.is_empty());
    assert_eq!(
        dawsha_desktop::mini::visible_rows(&restarted.panes, &restarted.mini_hidden).len(),
        1
    );
}

#[test]
fn mini_controls_toggle_fold_compact_and_idle_visibility() {
    let mut app = app_with(&[(7, "powershell.exe")]);
    let _ = update(&mut app, Msg::MiniToggleFold);
    let _ = update(&mut app, Msg::MiniToggleCompact);
    let _ = update(&mut app, Msg::MiniToggleIdle);
    assert!(app.settings.mini_folded);
    assert!(app.settings.mini_compact);
    assert!(app.settings.mini_idle_open);
    let _ = update(&mut app, Msg::MiniToggleSound);
    assert!(app.settings.notification_sound);
    let _ = update(&mut app, Msg::MiniNew);
    assert!(app.mini.start.is_some());
}

#[test]
fn hidden_startup_preference_changes_through_settings_message() {
    let mut app = app_with(&[(7, "powershell.exe")]);
    let _ = update(&mut app, Msg::SetStartHidden(true));
    assert!(app.settings.start_hidden);
    let _ = update(&mut app, Msg::SetStartHidden(false));
    assert!(!app.settings.start_hidden);
}

#[test]
fn notification_sound_setting_changes_through_the_window_message() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    assert!(
        !app.settings.notification_sound,
        "Electron defaults sound off"
    );

    let _ = update(&mut app, Msg::SetNotificationSound(true));
    assert!(app.settings.notification_sound);
    let _ = update(&mut app, Msg::SetNotificationSound(false));
    assert!(!app.settings.notification_sound);
}

#[test]
fn unseen_agent_turns_emit_one_done_session_notification() {
    use dawsha_desktop::app::done_notices;
    use dawsha_status::rules::RuleState;

    let mut app = app_with(&[(3, "cmd.exe /k claude")]);
    app.window_focused = false;
    app.panes[0].activity = Some(RuleState::Working);
    assert!(done_notices(&mut app).is_empty());

    app.panes[0].activity = Some(RuleState::Idle);
    assert!(
        done_notices(&mut app).is_empty(),
        "one idle scan is not settled"
    );
    assert_eq!(done_notices(&mut app), vec![SessionId(3)]);
    assert!(
        done_notices(&mut app).is_empty(),
        "the turn is announced once"
    );
}

#[test]
fn toast_approval_only_answers_the_same_visible_prompt() {
    let prompt = "Run npm test?\nDo you want to proceed?\n1. Yes\n2. No";
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.panes[0].snapshot.lines = vec![prompt.into()];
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
fn todo_feed_updates_the_session_model_and_emits_completion_only_after_a_change() {
    use dawsha_chat::todo::Progress;

    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.notification_folder =
        Some(std::env::temp_dir().join(format!("dawsha-todo-window-test-{}", std::process::id())));
    app.window_focused = false;
    let pending = Progress {
        done: 1,
        total: 2,
        current: "Run tests".into(),
    };
    let _ = update(
        &mut app,
        Msg::TodoFeedLoaded(vec![(SessionId(1), Some(pending), Vec::new())]),
    );
    assert_eq!(
        dawsha_desktop::app::todo_feed::progress_line(&app.todo_feed[&SessionId(1)]),
        "To-dos 1/2 · Run tests"
    );

    let complete = Progress {
        done: 2,
        total: 2,
        current: String::new(),
    };
    let _ = update(
        &mut app,
        Msg::TodoFeedLoaded(vec![(SessionId(1), Some(complete.clone()), Vec::new())]),
    );
    assert_eq!(app.todo_feed.get(&SessionId(1)), Some(&complete));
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
        theme: dawsha_desktop::settings::Theme::Nord,
        ..Settings::default()
    };
    let preview = dawsha_desktop::settings_transfer::ImportPreview {
        path: std::env::temp_dir().join(format!("dawsha-import-{}.json", std::process::id())),
        settings: expected.clone(),
        base: Box::new(Settings::default()),
        provided: vec!["theme".into()],
        changed: vec!["theme".into()],
        lines: vec!["Theme: Dawsha → Nord".into()],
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
            theme: dawsha_desktop::settings::Theme::Nord,
            ..Settings::default()
        },
        base: Box::new(Settings::default()),
        provided: vec!["theme".into()],
        changed: vec!["theme".into()],
        lines: vec!["Theme: Dawsha → Nord".into()],
        replacing: None,
    };
    let _ = update(&mut app, Msg::SettingsImported(Ok(Some(Box::new(preview)))));
    app.settings.theme = dawsha_desktop::settings::Theme::Paper;

    let _ = update(&mut app, Msg::ApplySettingsImport);

    assert_eq!(app.settings.theme, dawsha_desktop::settings::Theme::Paper);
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
fn pip_walks_to_panes_over_the_terminals_only() {
    use dawsha_desktop::app::Layout;
    use dawsha_desktop::view::pip_walks;
    assert!(pip_walks(Layout::Grid));
    assert!(pip_walks(Layout::Focus));
    for layout in [
        Layout::Home,
        Layout::Missions,
        Layout::Services,
        Layout::Delivery,
        Layout::Chat,
    ] {
        assert!(!pip_walks(layout));
    }
}

#[test]
fn the_bundled_app_icon_decodes() {
    let (pixels, width, height) = dawsha_desktop::app_icon::rgba().expect("icon decodes");
    assert!(width >= 256 && height >= 256);
    assert_eq!(pixels.len(), (width * height * 4) as usize);
    assert!(dawsha_desktop::app_icon::window_icon().is_some());
}
