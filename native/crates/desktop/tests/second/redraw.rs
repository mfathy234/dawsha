//! Which windows are repainted after a message.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Delta, Snapshot};
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::redraw::{settle, Cause};
use dawsha_desktop::settings::Settings;
use dawsha_status::rules::RuleState;
use iced::window;
use std::time::{Duration, Instant};

/// Two sessions, both windows open, the first pane filling the main window and everything already repainted.
fn app_at_rest(now: Instant) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    for id in [1, 2] {
        let session = SessionId(id);
        let command = "claude.exe".to_string();
        apply(&mut app, Message::Info { session, command });
        apply(
            &mut app,
            Message::Snapshot(Snapshot {
                session,
                generation: 1,
                seq: 0,
                cols: 20,
                rows: 4,
                lines: vec![String::new(); 4],
                styles: Vec::new(),
                cursor: Cursor { row: 0, col: 0 },
            }),
        );
    }
    let _ = update(&mut app, Msg::SetLayout(Layout::Focus));
    app.focused = 0;
    app.main_window = Some(window::Id::unique());
    app.mini_window = Some(window::Id::unique());
    settle(&mut app, Cause::Person, now);
    taken(&mut app);
    app
}

/// What the last message marked, main window first; the marks are cleared as the window clears them.
fn taken(app: &mut App) -> (bool, bool) {
    (
        std::mem::take(&mut app.redraw.main),
        std::mem::take(&mut app.redraw.mini),
    )
}

fn print(app: &mut App, session: u64, text: &str) {
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == SessionId(session));
    let seq = pane.map_or(0, |pane| pane.snapshot.seq) + 1;
    apply(
        app,
        Message::Delta(Delta {
            session: SessionId(session),
            generation: 1,
            seq,
            rows: vec![(0, text.to_string())],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
}

#[test]
fn output_repaints_only_the_window_that_draws_it() {
    let start = Instant::now();
    let mut app = app_at_rest(start);
    let later = start + Duration::from_millis(200);

    print(&mut app, 2, "a hidden pane");
    settle(&mut app, Cause::Output, later);
    assert_eq!(taken(&mut app), (false, false));

    print(&mut app, 1, "the pane on screen");
    settle(&mut app, Cause::Output, later);
    assert_eq!(taken(&mut app), (true, false));

    app.main_minimized = true;
    print(&mut app, 1, "a minimised window");
    settle(&mut app, Cause::Output, later);
    assert_eq!(taken(&mut app), (false, false));
}

#[test]
fn an_idle_tick_repaints_nothing_and_a_changed_state_repaints_both() {
    let start = Instant::now();
    let mut app = app_at_rest(start);

    settle(&mut app, Cause::Clock, start + Duration::from_millis(600));
    assert_eq!(taken(&mut app), (false, false));

    app.panes[1].activity = Some(RuleState::Blocked);
    settle(&mut app, Cause::Clock, start + Duration::from_millis(800));
    assert_eq!(taken(&mut app), (true, true));
}

#[test]
fn a_persons_message_repaints_both_windows_at_once() {
    let start = Instant::now();
    let mut app = app_at_rest(start);
    settle(&mut app, Cause::Person, start);
    assert_eq!(taken(&mut app), (true, true));
}
