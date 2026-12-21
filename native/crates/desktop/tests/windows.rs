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
fn a_row_in_the_mini_window_focuses_its_session() {
    let mut app = app_with_two_sessions();
    let _ = update(&mut app, Msg::MiniFocus(1));
    assert_eq!(app.focused, 1);
    let _ = update(&mut app, Msg::MiniFocus(9));
    assert_eq!(app.focused, 1, "an unknown row changes nothing");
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
