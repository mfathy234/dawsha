//! Seeking and searching a recording happen off the window's thread; an answer that arrives late is dropped.

use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::recording_replay::{Replay, ReplaySearchHit};
use dawsha_desktop::settings::Settings;
use std::sync::Arc;

const CAST: &str = "{\"version\":2,\"width\":30,\"height\":5}\n\
[0,\"o\",\"first\\r\\n\"]\n[0.5,\"o\",\"مرحبا last\\r\\n\"]";

fn replay(id: &str) -> Replay {
    let parsed = Replay::parse(id.into(), id.into(), "codex".into(), CAST).expect("cast parses");
    Replay::from_parsed(id.into(), id.into(), "codex".into(), parsed)
}

fn open(id: &str) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.recording_replay = Some(replay(id));
    app
}

fn seeked(app: &App, at: f64) -> Arc<Replay> {
    let mut copy = app.recording_replay.as_ref().expect("open").worker_copy();
    copy.seek_to(at);
    Arc::new(copy)
}

fn hit() -> ReplaySearchHit {
    ReplaySearchHit {
        at_ms: 1.0,
        line: "old".into(),
    }
}

#[test]
fn a_seek_that_ends_after_the_page_closed_does_not_reopen_it() {
    let mut app = open("2026-12-21/one");
    let _ = update(&mut app, Msg::ReplaySeek(100.0));
    let (open_request, request) = (app.recording_request, app.recording_seek_request);
    let late = seeked(&app, 100.0);
    let _ = update(&mut app, Msg::CloseRecordingReplay);
    let _ = update(&mut app, Msg::ReplaySeeked(open_request, request, Ok(late)));
    assert!(app.recording_replay.is_none());
}

#[test]
fn a_seek_of_the_earlier_recording_does_not_replace_the_one_opened_since() {
    let mut app = open("2026-12-21/one");
    let _ = update(&mut app, Msg::ReplaySeek(100.0));
    let (open_request, request) = (app.recording_request, app.recording_seek_request);
    let late = seeked(&app, 100.0);
    let _ = update(&mut app, Msg::ReadRecording("2026-12-21/two".into()));
    assert!(app.recording_seek_target.is_none());
    app.recording_replay = Some(replay("2026-12-21/two"));
    let _ = update(&mut app, Msg::ReplaySeeked(open_request, request, Ok(late)));
    assert_eq!(
        app.recording_replay.as_ref().map(|r| r.id.as_str()),
        Some("2026-12-21/two")
    );
}

#[test]
fn a_finished_seek_keeps_the_speed_chosen_while_it_ran() {
    let mut app = open("2026-12-21/one");
    let _ = update(&mut app, Msg::ReplaySeek(100.0));
    let late = seeked(&app, 100.0);
    let _ = update(&mut app, Msg::ReplaySpeed(16));
    let (open_request, request) = (app.recording_request, app.recording_seek_request);
    let _ = update(&mut app, Msg::ReplaySeeked(open_request, request, Ok(late)));
    assert_eq!(app.recording_replay.as_ref().map(|r| r.speed), Some(16));
}

#[test]
fn a_failed_seek_says_so_and_the_next_try_gets_a_screen_back() {
    let mut app = open("2026-12-21/one");
    let _ = update(&mut app, Msg::ReplaySeek(100.0));
    let (open_request, request) = (app.recording_request, app.recording_seek_request);
    let _ = update(
        &mut app,
        Msg::ReplaySeeked(open_request, request, Err("The seek failed.".into())),
    );
    assert_eq!(app.replay_seek_error.as_deref(), Some("The seek failed."));
    let stuck = app.recording_replay.as_ref().expect("still open");
    assert!(!stuck.has_screen());
    let mut usable = stuck.with_screen();
    usable.seek_to(usable.total_ms);
    assert!(usable.snapshot().lines.iter().any(|l| l.contains("first")));
    let _ = update(&mut app, Msg::ReplaySeek(100.0));
    assert!(app.replay_seek_error.is_none());
    assert!(app.recording_seek_target.is_some());
}

#[test]
fn a_new_seek_keeps_a_timing_change_the_worker_has_not_taken_yet() {
    let target = dawsha_desktop::recording_replay::ReplaySeekTarget::new(1, 0.0);
    target.set_skip_idle(2, 0.0, false);
    target.seek(3, 50.0);
    assert_eq!(target.latest(), (3, 50.0, Some(false)));
}

#[test]
fn typing_in_the_search_box_does_not_search_on_the_window_thread() {
    let mut app = open("2026-12-21/one");
    let _ = update(&mut app, Msg::ReplaySearch("first".into()));
    assert_eq!(app.replay_search_query, "first");
    assert!(app.replay_search_hits.is_empty());
    assert!(app.replay_searching);
}

#[test]
fn only_the_newest_search_answer_is_shown() {
    let mut app = open("2026-12-21/one");
    let _ = update(&mut app, Msg::ReplaySearch("fir".into()));
    let old = app.replay_search_request;
    let _ = update(&mut app, Msg::ReplaySearch("first".into()));
    let _ = update(&mut app, Msg::ReplaySearched(old, vec![hit()]));
    assert!(app.replay_search_hits.is_empty() && app.replay_searching);
    let new = app.replay_search_request;
    let _ = update(&mut app, Msg::ReplaySearched(new, vec![hit()]));
    assert_eq!(app.replay_search_hits.len(), 1);
    assert!(!app.replay_searching);
}

#[test]
fn an_answer_for_cleared_or_closed_search_is_dropped() {
    let mut app = open("2026-12-21/one");
    let _ = update(&mut app, Msg::ReplaySearch("first".into()));
    let old = app.replay_search_request;
    let _ = update(&mut app, Msg::ReplaySearch(String::new()));
    assert!(!app.replay_searching);
    let _ = update(&mut app, Msg::ReplaySearched(old, vec![hit()]));
    assert!(app.replay_search_hits.is_empty());
    let _ = update(&mut app, Msg::ReplaySearch("first".into()));
    let old = app.replay_search_request;
    let _ = update(&mut app, Msg::CloseRecordingReplay);
    let _ = update(&mut app, Msg::ReplaySearched(old, vec![hit()]));
    assert!(app.replay_search_hits.is_empty());
}

#[test]
fn the_background_search_finds_arabic_lines() {
    let search = replay("2026-12-21/one").searcher();
    assert_eq!(search("مرحبا").len(), 1);
    assert!(search("  ").is_empty());
}

#[test]
fn going_to_another_view_closes_the_replay() {
    use dawsha_desktop::app::Layout;
    let mut app = open("2026-12-21/one");
    let _ = update(&mut app, Msg::SetLayout(Layout::Grid));
    assert!(app.recording_replay.is_none());
}

#[test]
fn escape_leaves_the_replay() {
    use iced::keyboard::{key, Event, Key, Location, Modifiers};
    let mut app = open("2026-12-21/one");
    let escape = Event::KeyPressed {
        key: Key::Named(key::Named::Escape),
        modified_key: Key::Named(key::Named::Escape),
        physical_key: key::Physical::Code(key::Code::Escape),
        location: Location::Standard,
        modifiers: Modifiers::default(),
        text: None,
        repeat: false,
    };
    let _ = update(&mut app, Msg::Key(escape));
    assert!(app.recording_replay.is_none(), "Escape closes the page");
}

#[test]
fn enter_in_the_search_box_goes_through_the_matches_and_pauses() {
    let mut app = open("2026-12-21/one");
    app.replay_search_hits = vec![
        ReplaySearchHit {
            at_ms: 0.0,
            line: "a".into(),
        },
        ReplaySearchHit {
            at_ms: 500.0,
            line: "b".into(),
        },
    ];
    let _ = update(&mut app, Msg::SetReplayPlaying(true));
    let _ = update(&mut app, Msg::ReplaySearchNext);
    assert_eq!(app.replay_search_current, Some(0));
    assert!(!app.recording_replay.as_ref().is_some_and(|r| r.playing));
    let _ = update(&mut app, Msg::ReplaySearchNext);
    assert_eq!(app.replay_search_current, Some(1));
    let _ = update(&mut app, Msg::ReplaySearchNext);
    assert_eq!(app.replay_search_current, Some(0));
}

#[test]
fn a_marker_at_either_end_of_the_recording_can_be_drawn() {
    use dawsha_desktop::ui::{self, Look, SeekMarker};
    let settings = Settings::default();
    let look = Look::new(dawsha_desktop::theme::palette(
        settings.theme,
        settings.accent,
    ));
    for share in [0.0, 1.0, 7.0] {
        let marker = SeekMarker {
            share,
            color: iced::Color::WHITE,
            tip: "Session ended".into(),
            on_press: Msg::ReplaySeek(0.0),
        };
        let _ = ui::seek_markers(&look, vec![marker]);
    }
}
