//! The Mini window and the main window as messages change them: opening and closing, remembering
//! the place, focusing a session from the Mini window, Pip, and the Pip setting.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::away_card::AwayMsg;
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_status::rules::RuleState;
use iced::window;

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
fn got_it_keeps_the_away_card_closed_after_a_reload() {
    let mut app = app_with_two_sessions();
    let main = window::Id::unique();
    app.main_window = Some(main);
    app.panes[1].activity = Some(RuleState::Working);

    let _ = update(&mut app, Msg::Window(main, window::Event::Unfocused));
    app.away_since = Some(std::time::Instant::now() - std::time::Duration::from_secs(21 * 60));
    app.panes[1].activity = Some(RuleState::Idle);
    app.away_watch_at = None;
    let _ = update(&mut app, Msg::Tick);
    let _ = update(&mut app, Msg::Window(main, window::Event::Focused));

    let reload = |app: &App| {
        dawsha_desktop::settings::parse(&dawsha_desktop::settings::to_json(&app.settings)).0
    };
    let card = reload(&app).away_card.expect("the card survives a restart");
    assert_eq!((card.events.len(), card.worked), (1, 1));
    let _ = update(&mut app, Msg::Away(AwayMsg::GotIt));
    assert_eq!(reload(&app).away_card, None);
}

const BOXED: &str = "────────────\n Bash command\n Test\n╌╌╌╌╌╌╌╌╌╌\nnpm test\n╌╌╌╌╌╌╌╌╌╌\nDo you want to proceed?\n1. Yes\n2. No";

#[test]
fn mini_permission_buttons_use_the_current_prompt_and_answer_it() {
    let prompt = BOXED;
    let mut app = app_with_two_sessions();
    app.panes[1].snapshot.lines = prompt.split('\n').map(Into::into).collect();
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
