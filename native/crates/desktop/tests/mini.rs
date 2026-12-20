//! The Mini window's view model, its window settings and the settings it saves.

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::mini::{
    bounds_of, pill_for, rows, summary, waiting, window_settings, Pill, DEFAULT_SIZE, MAX_SIZE,
    MIN_SIZE,
};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::{parse, to_json, MiniBounds, Settings};
use dawsha_status::rules::RuleState;
use iced::window;
use iced::{Point, Size};

fn pane(id: u64, name: &str, kind: Kind, activity: Option<RuleState>) -> Pane {
    let snapshot = Snapshot {
        session: SessionId(id),
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 2,
        lines: vec![String::new(), String::new()],
        styles: vec![],
        cursor: Cursor { row: 0, col: 0 },
    };
    let mut p = Pane::new(snapshot, kind);
    p.name = name.to_string();
    p.activity = activity;
    p
}

#[test]
fn pills_follow_the_screen_and_an_ended_program() {
    let mut ended = pane(1, "Shell", Kind::Shell, None);
    ended.exit = Some(Some(0));
    assert_eq!(pill_for(&ended), Pill::Ended);
    let blocked = pane(2, "Claude Code", Kind::Claude, Some(RuleState::Blocked));
    assert_eq!(pill_for(&blocked), Pill::NeedsYou);
    let working = pane(3, "Codex", Kind::Codex, Some(RuleState::Working));
    assert_eq!(pill_for(&working), Pill::Working);
    let idle = pane(4, "Antigravity", Kind::Antigravity, Some(RuleState::Idle));
    assert_eq!(pill_for(&idle), Pill::Idle);
    let unknown = pane(5, "Claude Code 2", Kind::Claude, None);
    assert_eq!(pill_for(&unknown), Pill::Idle);
    assert_eq!(pill_for(&pane(6, "Shell 2", Kind::Shell, None)), Pill::Idle);
}

#[test]
fn rows_list_needs_you_then_working_then_the_rest_keeping_pane_order() {
    let panes = vec![
        pane(1, "Shell", Kind::Shell, None),
        pane(2, "Claude Code", Kind::Claude, Some(RuleState::Working)),
        pane(3, "Codex", Kind::Codex, Some(RuleState::Blocked)),
        pane(4, "Claude Code 2", Kind::Claude, Some(RuleState::Idle)),
        pane(
            5,
            "Antigravity",
            Kind::Antigravity,
            Some(RuleState::Blocked),
        ),
    ];
    let list = rows(&panes);
    let order: Vec<(usize, &str, Pill)> = list
        .iter()
        .map(|r| (r.pane, r.title.as_str(), r.pill))
        .collect();
    assert_eq!(
        order,
        vec![
            (2, "Codex", Pill::NeedsYou),
            (4, "Antigravity", Pill::NeedsYou),
            (1, "Claude Code", Pill::Working),
            (0, "Shell", Pill::Idle),
            (3, "Claude Code 2", Pill::Idle),
        ]
    );
    assert_eq!(list[2].kind, Kind::Claude);
}

#[test]
fn the_waiting_count_and_summary_say_how_many_need_you() {
    assert_eq!(summary(&rows(&[])), "No sessions");
    let one = vec![pane(1, "Shell", Kind::Shell, None)];
    assert_eq!(summary(&rows(&one)), "1 session");
    let three = vec![
        pane(1, "Shell", Kind::Shell, None),
        pane(2, "Claude Code", Kind::Claude, Some(RuleState::Blocked)),
        pane(3, "Codex", Kind::Codex, Some(RuleState::Working)),
    ];
    let list = rows(&three);
    assert_eq!(waiting(&list), 1);
    assert_eq!(summary(&list), "3 sessions, 1 needs you");
}

#[test]
fn a_new_mini_window_is_default_sized_and_placed_by_the_system() {
    let settings = window_settings(None);
    assert_eq!(settings.size, DEFAULT_SIZE);
    assert!(matches!(settings.position, window::Position::Default));
    assert_eq!(settings.min_size, Some(MIN_SIZE));
    assert_eq!(settings.max_size, Some(MAX_SIZE));
    assert!(matches!(settings.level, window::Level::AlwaysOnTop));
    assert!(!settings.decorations);
    assert!(
        !settings.exit_on_close_request,
        "closing the Mini window must not quit"
    );
    assert!(settings.platform_specific.skip_taskbar);
}

#[test]
fn a_saved_place_is_used_and_its_size_kept_within_the_limits() {
    let saved = MiniBounds {
        x: 120.0,
        y: 340.0,
        width: 2000.0,
        height: 200.0,
    };
    let settings = window_settings(Some(saved));
    assert_eq!(settings.size, Size::new(MAX_SIZE.width, 200.0));
    assert!(matches!(
        settings.position,
        window::Position::Specific(p) if p == Point::new(120.0, 340.0)
    ));
}

#[test]
fn a_moved_or_resized_window_is_remembered_as_its_place() {
    let bounds = bounds_of(Point::new(10.0, 20.0), Size::new(360.0, 480.0));
    assert_eq!(
        bounds,
        MiniBounds {
            x: 10.0,
            y: 20.0,
            width: 360.0,
            height: 480.0,
        }
    );
}

#[test]
fn companion_and_mini_bounds_round_trip_through_settings() {
    let settings = Settings {
        companion: false,
        mini_bounds: Some(MiniBounds {
            x: 5.0,
            y: 6.0,
            width: 320.0,
            height: 400.0,
        }),
        ..Settings::default()
    };
    let (back, warnings) = parse(&to_json(&settings));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back, settings);
    assert!(Settings::default().companion);
    assert_eq!(Settings::default().mini_bounds, None);
}

#[test]
fn bad_companion_and_mini_bounds_fall_back_with_a_warning() {
    let (s, warnings) =
        parse(r#"{"companionEnabled":"yes","miniBounds":{"x":1,"y":2,"width":0,"height":10}}"#);
    assert!(s.companion);
    assert_eq!(s.mini_bounds, None);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    let (s, warnings) = parse(r#"{"miniBounds":null}"#);
    assert_eq!(s.mini_bounds, None);
    assert!(warnings.is_empty());
}
