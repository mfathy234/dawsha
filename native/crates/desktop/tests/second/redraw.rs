//! Which windows are repainted after a message.
use dawsha_chat::Turn;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Delta, Snapshot};
use dawsha_debug::model::DebugEvent;
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::chat_log::LogRead;
use dawsha_desktop::files_ui::FilesMsg;
use dawsha_desktop::home_todos::HomeTodo;
use dawsha_desktop::pane::Kind;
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
fn minimising_leaves_the_terminals_at_their_size() {
    let mut app = app_at_rest(Instant::now());
    let main = app.main_window.expect("the main window");
    let size = iced::Size::new(1600.0, 900.0);
    let resized = |size| Msg::Window(main, window::Event::Resized(size));
    let _ = update(&mut app, resized(size));

    // Windows says a minimised window is nothing wide and nothing high.
    let _ = update(&mut app, resized(iced::Size::ZERO));
    assert!(app.main_minimized);
    assert_eq!(app.window, size);
    // Mini may still show, but nothing needs a read per frame.
    app.mini_window = Some(window::Id::unique());
    assert!(dawsha_desktop::wake::seen(&app));
    assert!(!dawsha_desktop::wake::reads_every_frame(&app));

    let _ = update(&mut app, resized(size));
    assert!(!app.main_minimized);
}

#[test]
fn a_minimised_window_rests_and_comes_back_as_it_was() {
    use iced::advanced::widget::Tree;
    use iced::widget::{scrollable, space};

    let long_ago = Instant::now() - Duration::from_secs(5);
    let mut app = app_at_rest(long_ago);
    assert!(!app.main_sleeps());
    app.main_minimized = true;
    assert!(app.main_sleeps());
    settle(&mut app, Cause::Person, Instant::now());
    assert!(!app.main_sleeps(), "what a person asked for reaches it");

    let shown = || dawsha_desktop::ui::frame_limit::<Msg>(scrollable(space()));
    let mut tree = Tree::new(shown());
    let kept = tree.children[0].tag;
    tree.diff(dawsha_desktop::ui::asleep(Msg::MainMinimized(false)));
    assert_eq!(tree.children[0].tag, kept);
    tree.diff(shown());
    assert_eq!(tree.children[0].tag, kept);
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

#[test]
fn a_chat_read_that_found_nothing_new_repaints_nothing() {
    let mut app = app_at_rest(Instant::now());
    let session = SessionId(1);
    app.chat.ensure(session).start(session, Kind::Claude);
    app.chat.select(Some(session));
    let read = |text: &str| {
        Msg::ChatRead(
            session,
            None,
            Ok(LogRead {
                turns: vec![Turn {
                    role: "assistant".to_string(),
                    text: text.to_string(),
                    ..Turn::default()
                }],
                handovers: 0,
                todo: None,
                plan: Vec::new(),
                ask: None,
                background: Vec::new(),
                images: Vec::new(),
                image_start: 0,
            }),
        )
    };

    let _ = update(&mut app, read("first"));
    assert!(taken(&mut app).0);

    let _ = update(&mut app, read("first"));
    assert!(!taken(&mut app).0);

    let _ = update(&mut app, read("second"));
    assert!(taken(&mut app).0);
}

#[test]
fn a_debug_poll_that_found_nothing_new_repaints_nothing() {
    let mut app = app_at_rest(Instant::now());
    let poll = || Msg::Files(FilesMsg::DebugEvents(vec![DebugEvent::Apps(Vec::new())]));
    let _ = update(&mut app, poll());
    assert_eq!(taken(&mut app), (false, false));
}

#[test]
fn a_note_an_agent_added_repaints_at_the_next_tick() {
    let start = Instant::now();
    let mut app = app_at_rest(start);
    app.settings.home_todos.push(HomeTodo {
        id: "1".to_string(),
        text: "From the agent".to_string(),
        note: true,
        ..HomeTodo::default()
    });
    settle(&mut app, Cause::Clock, start + Duration::from_millis(600));
    assert!(taken(&mut app).0);
}
