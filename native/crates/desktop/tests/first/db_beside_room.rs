//! The room the terminals, the database pane and the docked panel share, at the window sizes people use.

use dawsha_desktop::app::dock_resize::DockMsg;
use dawsha_desktop::app::sessions::SessionsMsg;
use dawsha_desktop::app::{update, App, BesideMsg, DbMsg, Layout, Msg};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::sessions_prefs::{DB_PANE_MIN, PANEL_MIN, SESSION_MIN};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::theme::GAP;

fn terminal(session: u64) -> Pane {
    Pane::new(
        dawsha_core::snapshot::Snapshot {
            session: dawsha_core::ids::SessionId(session),
            generation: 1,
            seq: 0,
            cols: 40,
            rows: 4,
            lines: vec![String::new(); 4],
            styles: vec![],
            cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
        },
        Kind::Claude,
    )
}

fn window(width: f32, folded: bool, left: bool, panel: bool) -> App {
    let mut settings = Settings::default();
    settings.sidebar.collapsed = folded;
    settings.sessions.db_pane.left = left;
    let mut app = App::new(None, String::new(), settings);
    app.settings_file = None;
    app.layout = Layout::Grid;
    app.window = iced::Size::new(width, 760.0);
    app.panes.push(terminal(1));
    app.panes.push(terminal(2));
    if panel {
        let _ = update(&mut app, Msg::TogglePanel);
        assert!(app.panel.open);
    }
    let _ = update(&mut app, Msg::Databases(DbMsg::Beside(BesideMsg::Open)));
    app
}

/// The spans on the x axis of everything in the sessions area, and the room they must stay in.
fn spans(app: &App) -> (Vec<(f32, f32)>, f32) {
    let room = app.window.width - app.sidebar_width() - 2.0 * GAP - app.drawer_span();
    let mut all: Vec<(f32, f32)> = app
        .visible()
        .iter()
        .map(|(_, rect)| (rect.x, rect.x + rect.w))
        .collect();
    if let Some(rect) = app.db_pane_rect() {
        all.push((rect.x, rect.x + rect.w));
    }
    (all, room)
}

fn check(app: &App, case: &str) {
    let (all, room) = spans(app);
    let database = app.db_pane_rect();
    let terminals = app.visible();
    assert!(!terminals.is_empty(), "{case}: terminals stay on screen");
    for (from, to) in &all {
        assert!(
            *from >= -0.5 && *to <= room + 0.5,
            "{case}: {from}..{to} leaves {room}"
        );
        assert!(
            to - from >= 200.0,
            "{case}: {from}..{to} is too narrow to use"
        );
    }
    if let Some(pane) = database {
        for (_, rect) in &terminals {
            let apart =
                rect.x + rect.w + GAP <= pane.x + 0.5 || pane.x + pane.w + GAP <= rect.x + 0.5;
            assert!(
                apart,
                "{case}: terminal {rect:?} and database {pane:?} overlap"
            );
        }
    }
}

#[test]
fn terminals_and_the_database_never_overlap() {
    for width in [1100.0, 1440.0, 1700.0, 2560.0] {
        for folded in [false, true] {
            for left in [false, true] {
                let app = window(width, folded, left, false);
                let case = format!("{width} folded={folded} left={left}");
                check(&app, &case);
                let pane = app.db_pane_rect().expect("the pane is on screen");
                assert_eq!(pane.x == 0.0, left, "{case}");
                assert!(pane.w <= 900.0, "{case}");
                assert_eq!(app.panes.len(), 2, "{case}: the pane is not a session");
            }
        }
    }
}

#[test]
fn with_the_docked_panel_all_three_stand_side_by_side_or_two_share_a_column() {
    for width in [1100.0, 1440.0, 1700.0, 2560.0] {
        for folded in [false, true] {
            let mut app = window(width, folded, false, true);
            let case = format!("{width} folded={folded}");
            let columns = app.columns();
            check(&app, &case);
            if !columns.shared {
                // Room for all: each keeps its least width and the panel stays outermost.
                assert!(app.drawer_shown() && app.db_pane_rect().is_some(), "{case}");
                assert!(
                    columns.db >= DB_PANE_MIN && columns.panel >= PANEL_MIN,
                    "{case}"
                );
                let narrowest = app
                    .visible()
                    .iter()
                    .map(|(_, rect)| rect.x + rect.w)
                    .fold(0.0, f32::max);
                assert!(
                    narrowest >= SESSION_MIN - 0.5,
                    "{case}: terminals have {narrowest}"
                );
                continue;
            }
            // One column: the database the person opened is in front, the panel is still open behind it.
            assert!(app.panel.open && app.db_beside.is_some(), "{case}");
            assert!(
                app.db_pane_rect().is_some() && !app.drawer_shown(),
                "{case}"
            );
            let _ = update(
                &mut app,
                Msg::Databases(DbMsg::Beside(BesideMsg::Front(false))),
            );
            assert!(app.db_pane_rect().is_none() && app.drawer_shown(), "{case}");
            assert!(
                app.panel.open && app.db_beside.is_some(),
                "{case}: nothing closed"
            );
            check(&app, &case);
            // Wide again, they stand side by side again.
            app.window.width = 2560.0;
            assert!(app.db_pane_rect().is_some() && app.drawer_shown(), "{case}");
        }
    }
    assert!(window(1100.0, false, false, true).columns().shared);
    assert!(!window(2560.0, false, false, true).columns().shared);
}

#[test]
fn the_database_moved_left_goes_to_the_panels_side_in_a_shared_column() {
    let app = window(1100.0, false, true, true);
    assert!(app.columns().shared);
    let pane = app.db_pane_rect().expect("in front");
    assert!(pane.x > 0.0);
    let wide = window(2560.0, false, true, true);
    assert_eq!(wide.db_pane_rect().expect("shown").x, 0.0);
}

#[test]
fn each_gap_moves_only_its_two_neighbours() {
    let dock = |app: &mut App, message| {
        let _ = update(app, Msg::Sessions(SessionsMsg::Dock(message)));
    };
    let mut app = window(2560.0, false, false, true);
    let before = (app.columns(), app.visible());
    dock(&mut app, DockMsg::Start);
    dock(&mut app, DockMsg::Drag(-100.0));
    dock(&mut app, DockMsg::End);
    let after = app.columns();
    assert_eq!(after.panel, before.0.panel + 100.0, "the panel grew");
    assert_eq!(after.db, before.0.db - 100.0, "the database gave the room");
    assert_eq!(app.visible(), before.1, "the terminals did not move");
    assert_eq!(app.settings.sessions.panel_width, after.panel);

    // The gap between the terminals and the database leaves the panel alone.
    let beside = |app: &mut App, message| {
        let _ = update(app, Msg::Databases(DbMsg::Beside(message)));
    };
    beside(&mut app, BesideMsg::DragStart);
    beside(&mut app, BesideMsg::Drag(-60.0));
    beside(&mut app, BesideMsg::DragEnd);
    assert_eq!(app.columns().panel, after.panel);
    assert_eq!(app.columns().db, after.db + 60.0);

    // Two presses bring the first width back; the panel never squeezes the terminals under their least.
    dock(&mut app, DockMsg::Reset);
    assert_eq!(app.settings.sessions.panel_width, 380.0);
    dock(&mut app, DockMsg::Start);
    dock(&mut app, DockMsg::Drag(-5000.0));
    dock(&mut app, DockMsg::End);
    assert!(app.columns().panel <= 640.0 && app.columns().db >= DB_PANE_MIN);

    // In a shared column the one gap sets the width of both.
    let mut small = window(1100.0, true, false, true);
    assert!(small.columns().shared);
    beside(&mut small, BesideMsg::DragStart);
    beside(&mut small, BesideMsg::Drag(40.0));
    beside(&mut small, BesideMsg::DragEnd);
    let shown = small.db_pane_rect().expect("in front").w;
    beside(&mut small, BesideMsg::Front(false));
    assert_eq!(small.drawer_width(), shown);
}
