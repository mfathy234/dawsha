//! The Mini window and the main window as messages change them: opening and closing, remembering
//! the place, focusing a session from the Mini window, Pip, and the Pip setting.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_status::rules::RuleState;
use iced::{window, Point, Size};

fn snap(id: u64) -> Snapshot {
    Snapshot {
        session: SessionId(id),
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 2,
        lines: vec![String::new(), String::new()],
        styles: vec![],
        cursor: Cursor { row: 0, col: 0 },
    }
}

fn app_with_two_sessions() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    for (id, command) in [(1, "powershell.exe"), (2, "claude")] {
        apply(
            &mut app,
            Message::Info {
                session: SessionId(id),
                command: command.to_string(),
            },
        );
        apply(&mut app, Message::Snapshot(snap(id)));
    }
    app
}

#[test]
fn the_mini_window_toggles_open_and_closed() {
    let mut app = app_with_two_sessions();
    let _ = update(&mut app, Msg::ToggleMini);
    assert!(app.mini_window.is_some());
    let _ = update(&mut app, Msg::ToggleMini);
    assert!(app.mini_window.is_none());
}

#[test]
fn closing_the_mini_window_forgets_it() {
    let mut app = app_with_two_sessions();
    let _ = update(&mut app, Msg::ToggleMini);
    let mini = app.mini_window.expect("opened");
    let _ = update(&mut app, Msg::Window(mini, window::Event::CloseRequested));
    assert!(app.mini_window.is_none());
    let _ = update(&mut app, Msg::ToggleMini);
    let reopened = app.mini_window.expect("reopened");
    let _ = update(&mut app, Msg::Window(reopened, window::Event::Closed));
    assert!(app.mini_window.is_none());
}

#[test]
fn moving_and_resizing_the_mini_window_remembers_its_place() {
    let mut app = app_with_two_sessions();
    let _ = update(&mut app, Msg::ToggleMini);
    let mini = app.mini_window.expect("opened");
    let _ = update(
        &mut app,
        Msg::Window(mini, window::Event::Moved(Point::new(40.0, 50.0))),
    );
    let _ = update(
        &mut app,
        Msg::Window(mini, window::Event::Resized(Size::new(320.0, 410.0))),
    );
    let saved = app.settings.mini_bounds.expect("remembered");
    assert_eq!(
        (saved.x, saved.y, saved.width, saved.height),
        (40.0, 50.0, 320.0, 410.0)
    );
}

#[test]
fn the_main_window_keeps_its_size_and_is_not_the_mini_window() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    let _ = update(
        &mut app,
        Msg::Window(main, window::Event::Resized(Size::new(900.0, 600.0))),
    );
    assert_eq!(app.window, Size::new(900.0, 600.0));
    let _ = update(&mut app, Msg::ToggleMini);
    let mini = app.mini_window.expect("opened");
    let _ = update(
        &mut app,
        Msg::Window(mini, window::Event::Resized(Size::new(200.0, 200.0))),
    );
    assert_eq!(app.window, Size::new(900.0, 600.0));
}

#[test]
fn returning_after_twenty_minutes_shows_waiting_sessions_in_catch_up() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    app.settings.catch_up = true;
    app.panes[1].activity = Some(RuleState::Blocked);

    let _ = update(&mut app, Msg::Window(main, window::Event::Unfocused));
    app.away_since = Some(std::time::Instant::now() - std::time::Duration::from_secs(21 * 60));
    let _ = update(&mut app, Msg::Window(main, window::Event::Focused));

    let rows = app.catch_up.as_ref().expect("catch-up opens on return");
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.rows[0].session, SessionId(2));
    assert_eq!(rows.rows[0].label, "Needs you · 21m");
    {
        let _view = dawsha_desktop::view::view(&app, main);
    }
    let _ = update(&mut app, Msg::FocusCatchUp(SessionId(2)));
    assert!(app.catch_up.is_none());
    assert_eq!(app.focused, 1);
}

#[test]
fn catch_up_does_not_call_worked_sessions_done_without_new_output() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    app.settings.catch_up = true;
    app.panes[1].activity = Some(RuleState::Working);

    let _ = update(&mut app, Msg::Window(main, window::Event::Unfocused));
    app.away_since = Some(std::time::Instant::now() - std::time::Duration::from_secs(21 * 60));
    app.away_watch_at = None;
    let _ = update(&mut app, Msg::Tick);
    app.panes[1].activity = Some(RuleState::Idle);
    app.panes[1].exit = Some(Some(0));
    app.away_worked.insert(SessionId(2));
    app.away_watch_at = None;
    let _ = update(&mut app, Msg::Tick);
    let _ = update(&mut app, Msg::Window(main, window::Event::Focused));

    assert!(app.catch_up.is_none());
}

#[test]
fn catch_up_calls_a_session_done_when_its_output_changed_while_away() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    app.settings.catch_up = true;
    app.panes[1].activity = Some(RuleState::Working);

    let _ = update(&mut app, Msg::Window(main, window::Event::Unfocused));
    app.away_since = Some(std::time::Instant::now() - std::time::Duration::from_secs(21 * 60));
    app.away_watch_at = None;
    let _ = update(&mut app, Msg::Tick);
    app.panes[1].activity = Some(RuleState::Idle);
    app.panes[1].exit = Some(Some(0));
    app.panes[1].snapshot.seq = app.panes[1].snapshot.seq.saturating_add(1);
    app.away_worked.insert(SessionId(2));
    app.away_unread.insert(SessionId(2));
    app.away_watch_at = None;
    let _ = update(&mut app, Msg::Tick);
    let _ = update(&mut app, Msg::Window(main, window::Event::Focused));

    let catch_up = app
        .catch_up
        .expect("new output is shown after a long absence");
    assert_eq!(catch_up.rows.len(), 1);
    assert_eq!(catch_up.rows[0].label, "Done");
}

#[test]
fn short_absences_do_not_open_catch_up() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    app.settings.catch_up = true;

    let _ = update(&mut app, Msg::Window(main, window::Event::Unfocused));
    app.panes[1].activity = Some(RuleState::Blocked);
    let _ = update(&mut app, Msg::Window(main, window::Event::Focused));

    assert!(app.catch_up.is_none());
}

#[test]
fn returning_from_a_long_hidden_interval_shows_catch_up() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    app.settings.catch_up = true;
    app.panes[1].activity = Some(RuleState::Blocked);

    let _ = update(&mut app, Msg::WindowVisible(false));
    app.away_since = Some(std::time::Instant::now() - std::time::Duration::from_secs(21 * 60));
    let _ = update(&mut app, Msg::WindowVisible(true));

    let catch_up = app
        .catch_up
        .as_ref()
        .expect("returning from hidden window opens catch-up");
    assert_eq!(catch_up.rows.len(), 1);
    assert_eq!(catch_up.rows[0].session, SessionId(2));
}

#[test]
fn catch_up_uses_the_wait_start_instead_of_the_whole_absence() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    app.settings.catch_up = true;
    app.panes[1].activity = Some(RuleState::Blocked);
    let _ = update(&mut app, Msg::Window(main, window::Event::Unfocused));
    app.away_since = Some(std::time::Instant::now() - std::time::Duration::from_secs(21 * 60));
    app.away_needs_since.insert(SessionId(2), 20 * 60_000);
    let _ = update(&mut app, Msg::Window(main, window::Event::Focused));

    let catch_up = app.catch_up.expect("waiting session appears");
    assert_eq!(catch_up.rows[0].label, "Needs you · 1m");
}

#[test]
fn catch_up_includes_a_failing_pull_request_check() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    app.settings.catch_up = true;
    let state = dawsha_devops::watch::parse_watched_pr(
        r#"{"number":34,"title":"Update","url":"https://github.com/o/r/pull/34","state":"OPEN","isDraft":false,"mergeStateStatus":"CLEAN","reviewDecision":"","headRefOid":"abcdef","headRefName":"feature","baseRefName":"main","statusCheckRollup":[{"__typename":"CheckRun","name":"build","workflowName":"CI","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://github.com/o/r/actions/runs/123"}]}"#,
    )
    .expect("failed pull request state parses");
    app.pr_watch.states.insert("2".into(), state);

    let _ = update(&mut app, Msg::Window(main, window::Event::Unfocused));
    app.away_since = Some(std::time::Instant::now() - std::time::Duration::from_secs(21 * 60));
    let _ = update(&mut app, Msg::Window(main, window::Event::Focused));

    let catch_up = app
        .catch_up
        .expect("failing check appears after a long absence");
    assert_eq!(catch_up.rows.len(), 1);
    assert_eq!(catch_up.rows[0].label, "CI failed");
    assert!(catch_up.rows[0].what.contains("PR #34"));
}

#[test]
fn focused_window_idle_for_five_minutes_starts_catch_up_absence() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    app.settings.catch_up = true;
    app.panes[1].activity = Some(RuleState::Blocked);
    let _ = update(&mut app, Msg::Window(main, window::Event::Focused));
    let _ = update(
        &mut app,
        Msg::AwayPoll(dawsha_system::away::AwayFacts {
            window_focused: true,
            locked: false,
            suspended: false,
            idle_seconds: 1_260,
        }),
    );
    let _ = update(
        &mut app,
        Msg::AwayPoll(dawsha_system::away::AwayFacts {
            window_focused: true,
            locked: false,
            suspended: false,
            idle_seconds: 0,
        }),
    );
    let catch_up = app.catch_up.expect("idle time is included in catch-up");
    assert_eq!(catch_up.rows.len(), 1);
    assert_eq!(catch_up.rows[0].label, "Needs you · 21m");
}

#[test]
fn a_row_in_the_mini_window_focuses_its_session() {
    let mut app = app_with_two_sessions();
    let _ = update(&mut app, Msg::MiniFocus(1));
    assert_eq!(app.focused, 1);
    let _ = update(&mut app, Msg::MiniFocus(9));
    assert_eq!(app.focused, 1, "an unknown row changes nothing");
}

#[test]
fn mini_controls_change_the_window_model_and_render_again() {
    let mut app = app_with_two_sessions();
    let _ = update(&mut app, Msg::ToggleMini);
    let mini = app.mini_window.expect("Mini opened");
    let _ = update(&mut app, Msg::MiniToggleFold);
    let _ = update(&mut app, Msg::MiniToggleCompact);
    let _ = update(&mut app, Msg::MiniToggleIdle);

    assert!(app.settings.mini_folded);
    assert!(app.settings.mini_compact);
    assert!(app.settings.mini_idle_open);
    let _view = dawsha_desktop::view::view(&app, mini);
}

#[test]
fn mini_permission_buttons_use_the_current_prompt_and_answer_it() {
    let prompt = "Run npm test?\nDo you want to proceed?\n1. Yes\n2. No";
    let mut app = app_with_two_sessions();
    app.panes[1].snapshot.lines = vec![prompt.into()];
    app.panes[1].activity = Some(RuleState::Blocked);
    assert_eq!(
        dawsha_desktop::mini::permission_prompt(&app.panes[1]).as_deref(),
        Some(prompt)
    );
    let _ = update(&mut app, Msg::ToggleMini);
    let mini = app.mini_window.expect("Mini opened");
    {
        let _view = dawsha_desktop::view::view(&app, mini);
    }
    let _ = update(
        &mut app,
        Msg::NotifyActivated(dawsha_desktop::notify_toast::Activation {
            session: 2,
            answer: Some(true),
            prompt: Some(prompt.into()),
        }),
    );
    assert!(matches!(app.unsent.last(), Some(Message::Input { bytes, .. }) if bytes == b"\r"));
}

#[test]
fn mini_message_composer_sends_to_the_selected_agent_and_renders() {
    let mut app = app_with_two_sessions();
    app.panes[1].kind = dawsha_desktop::pane::Kind::Claude;
    app.panes[1].activity = Some(RuleState::Working);
    let message = "راجع README الخاص بالمشروع";
    let _ = update(&mut app, Msg::MiniSelect(Some(SessionId(2))));
    let _ = update(&mut app, Msg::MiniDraft(message.into()));
    let _ = update(&mut app, Msg::ToggleMini);
    let mini = app.mini_window.expect("Mini opened");
    {
        let _view = dawsha_desktop::view::view(&app, mini);
    }

    let _ = update(&mut app, Msg::MiniSend);
    assert!(
        matches!(app.unsent.last(), Some(Message::Input { session, bytes }) if *session == SessionId(2) && bytes == message.as_bytes())
    );
    assert!(app.mini.draft().is_empty());
}

#[test]
fn mini_message_composer_refuses_a_session_that_is_waiting_for_approval() {
    let mut app = app_with_two_sessions();
    app.panes[1].kind = dawsha_desktop::pane::Kind::Claude;
    app.panes[1].activity = Some(RuleState::Blocked);
    let _ = update(&mut app, Msg::MiniSelect(Some(SessionId(2))));
    let _ = update(&mut app, Msg::MiniDraft("keep me".into()));
    let _ = update(&mut app, Msg::MiniSend);
    assert_eq!(app.status, "Answer the request above first.");
    assert_eq!(app.mini.draft(), "keep me");
    assert!(app.unsent.is_empty());
}

#[test]
fn mini_review_opens_source_control_for_the_selected_session() {
    use dawsha_desktop::app::Layout;
    use dawsha_desktop::files_ui::FilesMode;

    let mut app = app_with_two_sessions();
    let folder = std::env::temp_dir().join(format!("dawsha-mini-review-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temporary review folder is available");
    let folder_text = folder.to_string_lossy().into_owned();
    app.panes[1].launch = Some(dawsha_supervisor::pane_env::Launch {
        pid: 0,
        started_at: 0,
        cwd: folder_text.clone(),
    });
    let main = window::Id::unique();
    app.main_window = Some(main);
    let _ = update(&mut app, Msg::MiniReview(SessionId(2)));
    assert_eq!(app.layout, Layout::Files);
    assert_eq!(app.focused, 1);
    assert_eq!(app.files.mode, FilesMode::SourceControl);
    assert_eq!(app.files.folder.as_deref(), Some(folder_text.as_str()));
    let _view = dawsha_desktop::view::view(&app, main);
}

#[test]
fn mini_switch_agent_opens_chat_on_the_selected_agent() {
    use dawsha_desktop::app::Layout;

    let mut app = app_with_two_sessions();
    app.panes[1].kind = dawsha_desktop::pane::Kind::Claude;
    let main = window::Id::unique();
    app.main_window = Some(main);
    let _ = update(&mut app, Msg::MiniSwitchAgent(SessionId(2)));
    assert_eq!(app.layout, Layout::Chat);
    assert_eq!(app.chat.active_session(), Some(SessionId(2)));
    let _view = dawsha_desktop::view::view(&app, main);
}

#[test]
fn mini_plan_lines_arrive_with_a_window_message_and_render_in_the_mini_view() {
    let mut app = app_with_two_sessions();
    let plan = vec![
        dawsha_desktop::chat_log::PlanLine {
            label: "Read the workspace".into(),
            status: "completed".into(),
            active: None,
        },
        dawsha_desktop::chat_log::PlanLine {
            label: "Run tests".into(),
            status: "in_progress".into(),
            active: Some("Running tests".into()),
        },
    ];
    let _ = update(
        &mut app,
        Msg::TodoFeedLoaded(vec![(SessionId(2), None, plan.clone())]),
    );
    assert_eq!(app.todo_plans.get(&SessionId(2)), Some(&plan));

    let _ = update(&mut app, Msg::ToggleMini);
    let mini = app.mini_window.expect("Mini opened");
    let _view = dawsha_desktop::view::view(&app, mini);
}

#[test]
fn clicking_pip_focuses_the_session_that_waits() {
    let mut app = app_with_two_sessions();
    app.panes[1].activity = Some(RuleState::Blocked);
    let _ = update(&mut app, Msg::PetPressed);
    assert_eq!(app.focused, 1);
}

#[test]
fn pip_can_be_turned_off_and_back_on() {
    let mut app = app_with_two_sessions();
    assert!(app.settings.companion);
    let _ = update(&mut app, Msg::SetCompanion(false));
    assert!(!app.settings.companion);
    let _ = update(&mut app, Msg::SetCompanion(true));
    assert!(app.settings.companion);
}

#[test]
fn tray_pip_tracks_needs_and_working_sessions_from_window_state() {
    let mut app = app_with_two_sessions();
    app.panes[0].activity = Some(RuleState::Working);
    app.panes[1].activity = Some(RuleState::Blocked);
    assert_eq!(
        dawsha_desktop::tray::pip_state(&app.panes, app.settings.companion),
        Some(dawsha_desktop::tray::PipState::Needs)
    );

    app.panes[1].activity = Some(RuleState::Idle);
    assert_eq!(
        dawsha_desktop::tray::pip_state(&app.panes, app.settings.companion),
        Some(dawsha_desktop::tray::PipState::Working)
    );

    app.settings.companion = false;
    assert_eq!(
        dawsha_desktop::tray::pip_state(&app.panes, app.settings.companion),
        None
    );
}

#[test]
fn closing_the_main_window_quits_even_with_the_mini_window_open() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    let _ = update(&mut app, Msg::ToggleMini);
    let mini = app.mini_window.expect("opened");
    let _ = update(&mut app, Msg::Window(main, window::Event::CloseRequested));
    assert_eq!(
        app.mini_window,
        Some(mini),
        "the Mini window is left to the exit"
    );
}

#[test]
fn quit_message_uses_the_main_window_shutdown_path() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);

    let close_task = update(&mut app, Msg::Window(main, window::Event::CloseRequested));
    let quit_task = update(&mut app, Msg::Quit);

    assert_eq!(format!("{close_task:?}"), format!("{quit_task:?}"));
}
