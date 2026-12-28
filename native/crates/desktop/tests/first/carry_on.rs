//! Carrying on after a usage limit: when a session counts as stopped, what holds the message back, once per limit,
//! and when the PC is kept awake.

use dawsha_chat::{NoticeKind, Turn};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, update, App, CarryOnMsg, Msg};
use dawsha_desktop::awake::{left_running, Awake};
use dawsha_desktop::carry_on::Stop;
use dawsha_desktop::carry_on::{
    blocker, is_limit_menu, Armed, CarryOn, Facts, MARGIN_MS, TRIES_MAX,
};
use dawsha_desktop::carry_read::{codex_finished, stop_in, Stops};
use dawsha_desktop::carry_saved;
use dawsha_desktop::settings::Settings;
use dawsha_winsafe::PowerSource;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SESSION: SessionId = SessionId(1);

fn turn(role: &str, notice: Option<NoticeKind>) -> Turn {
    Turn {
        role: role.into(),
        text: "words".into(),
        notice,
        ..Turn::default()
    }
}

fn limit(resets_at: Option<i64>) -> Turn {
    turn("notice", Some(NoticeKind::Limit { resets_at }))
}

#[test]
fn a_session_is_stopped_only_while_a_limit_ends_its_log() {
    let stopped = [turn("user", None), limit(Some(9_000)), limit(None)];
    let stop = stop_in(&stopped).unwrap();
    assert_eq!(stop.resets_at, Some(9_000));
    assert!(!stop.worked);

    let after_work = [turn("user", None), turn("assistant", None), limit(None)];
    assert!(stop_in(&after_work).unwrap().worked);

    let moved_on = [limit(Some(9_000)), turn("user", None)];
    assert_eq!(stop_in(&moved_on), None);
}

#[test]
fn one_limit_gets_one_message_and_three_in_a_row_stop_it() {
    let mut carry = CarryOn::default();
    assert_eq!(carry.arm(SESSION, "a", 1_000, false, 2_000), Armed::No);
    assert_eq!(carry.arm(SESSION, "a", 5_000, false, 0), Armed::Yes);
    assert!(carry.due(5_000 + MARGIN_MS - 1).is_empty());
    assert_eq!(carry.due(5_000 + MARGIN_MS), vec![SESSION]);

    let ticket = carry.typed(SESSION).unwrap();
    assert_eq!(carry.take_typed(SESSION, ticket), Some("a".into()));
    assert_eq!(carry.arm(SESSION, "a", 5_000, false, 0), Armed::No);

    for reset in 1..i64::from(TRIES_MAX) {
        assert_eq!(carry.arm(SESSION, "a", 5_000 + reset, false, 0), Armed::Yes);
        carry.typed(SESSION);
    }
    assert_eq!(carry.arm(SESSION, "a", 9_000, false, 0), Armed::GaveUp);
    assert_eq!(carry.arm(SESSION, "a", 9_500, true, 0), Armed::Yes);
}

#[test]
fn a_cancelled_limit_stays_cancelled_and_loses_its_enter() {
    let mut carry = CarryOn::default();
    carry.arm(SESSION, "a", 5_000, false, 0);
    let ticket = carry.typed(SESSION).unwrap();
    assert!(carry.cancel(SESSION));
    assert_eq!(carry.take_typed(SESSION, ticket), None);
    assert_eq!(carry.arm(SESSION, "a", 5_000, false, 0), Armed::No);
    assert_eq!(carry.waiting_until(SESSION), None);
}

#[test]
fn anything_on_the_screen_or_in_the_input_holds_the_message() {
    let ready = Facts {
        same_agent: true,
        ..Facts::default()
    };
    assert_eq!(blocker(ready), None);
    let blocked = [
        Facts {
            same_agent: false,
            ..ready
        },
        Facts {
            ended: true,
            ..ready
        },
        Facts {
            working: true,
            ..ready
        },
        Facts {
            approval: true,
            ..ready
        },
        Facts {
            menu: true,
            ..ready
        },
        Facts {
            typed: true,
            ..ready
        },
    ];
    for facts in blocked {
        assert!(blocker(facts).is_some(), "{facts:?}");
    }
}

struct Fake {
    mains: Arc<AtomicBool>,
    awake: Arc<AtomicBool>,
}

impl PowerSource for Fake {
    fn on_mains(&mut self) -> bool {
        self.mains.load(Ordering::Relaxed)
    }

    fn hold(&mut self, awake: bool) -> bool {
        self.awake.store(awake, Ordering::Relaxed);
        true
    }
}

#[test]
fn the_pc_is_held_awake_only_for_work_on_mains_power() {
    let mains = Arc::new(AtomicBool::new(true));
    let held = Arc::new(AtomicBool::new(false));
    let mut awake = Awake::default();
    awake.power = Some(Box::new(Fake {
        mains: mains.clone(),
        awake: held.clone(),
    }));
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    let held = || held.load(Ordering::Relaxed);

    awake.tick(true, true, || false, at(0));
    assert!(held());
    awake.tick(true, false, || false, at(20));
    assert!(held(), "a short gap keeps it");
    awake.tick(true, false, || false, at(40));
    assert!(!held());

    awake.tick(true, true, || false, at(50));
    mains.store(false, Ordering::Relaxed);
    awake.tick(true, true, || false, at(60));
    assert!(!held(), "battery lets it sleep");

    mains.store(true, Ordering::Relaxed);
    awake.tick(true, true, || false, at(70));
    awake.tick(false, true, || false, at(71));
    assert!(!held(), "off lets go at once");

    awake.tick(true, true, || false, at(80));
    awake.tick(true, false, || true, at(200));
    assert!(held(), "a command left running keeps it");
    awake.tick(true, false, || true, at(80 + 2 * 60 * 60));
    awake.tick(true, false, || true, at(140 + 2 * 60 * 60));
    assert!(!held(), "but not all night");
}

#[test]
fn the_foot_of_the_screen_tells_what_was_left_running() {
    let foot = |mode: &str| format!("done · 1 shell still running\n❯\n───\n  main\n  {mode}");
    assert!(left_running(&foot(
        "⏵⏵ auto mode on · 1 shell · ↓ to manage"
    )));
    assert!(!left_running(&foot("⏵⏵ auto mode on (shift+tab to cycle)")));
}

fn stopped_app(resets_at: i64) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply(
        &mut app,
        Message::Info {
            session: SESSION,
            command: "claude".into(),
        },
    );
    apply(
        &mut app,
        Message::Snapshot(Snapshot {
            session: SESSION,
            generation: 1,
            seq: 1,
            cols: 80,
            rows: 1,
            lines: vec!["> ".into()],
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    app.panes[0].agent_session = Some("a".into());
    let stop = Stop {
        resets_at: Some(resets_at),
        worked: false,
    };
    let read = Stops {
        sessions: vec![(SESSION, "a".into(), Some(stop))],
        seen: Default::default(),
    };
    let _ = update(&mut app, Msg::CarryOn(CarryOnMsg::Read(read)));
    app
}

#[test]
fn typing_in_a_waiting_session_calls_it_off() {
    let later = chrono::Utc::now().timestamp_millis() + 3_600_000;
    let mut app = stopped_app(later);
    assert_eq!(app.carry_on.limits.waiting_until(SESSION), Some(later));
    let _ = update(&mut app, Msg::TypeShellHistory("hello".into()));
    assert_eq!(app.carry_on.limits.waiting_until(SESSION), None);
}

#[test]
fn a_codex_reply_that_used_up_the_limit_is_not_carried_on() {
    let full = || limit(Some(9_000));
    let (user, reply, tool) = (
        turn("user", None),
        turn("assistant", None),
        turn("tool", None),
    );
    assert!(codex_finished(&[user.clone(), reply.clone(), full()]));
    assert!(!codex_finished(&[user.clone(), reply, full(), limit(None)]));
    assert!(!codex_finished(&[user, tool, full()]));
}

#[test]
fn only_the_agents_own_limit_menu_is_closed_and_only_once() {
    let menu = "What do you want to do?\n\n\u{276f} 1. Stop and wait for limit to reset\n  2. Upgrade your plan\n\nEnter to confirm \u{b7} Esc to cancel";
    assert!(is_limit_menu(menu));
    let other =
        "Delete the folder?\n\n\u{276f} 1. Yes\n  2. No\n\nEnter to confirm \u{b7} Esc to cancel";
    assert!(!is_limit_menu(other));

    let mut carry = CarryOn::default();
    carry.arm(SESSION, "a", 5_000, false, 0);
    let due = 5_000 + MARGIN_MS;
    assert!(carry.close_menu(SESSION, due));
    assert!(carry.due(due + 1).is_empty(), "the agent redraws first");
    assert_eq!(carry.due(due + 60_000), vec![SESSION]);
    assert!(!carry.close_menu(SESSION, due + 60_000));
}

#[test]
fn a_cancelled_limit_stays_cancelled_after_a_restart() {
    let folder = std::env::temp_dir().join(format!("dawsha-limits-{}", std::process::id()));
    let mut carry = CarryOn::default();
    carry.arm(SESSION, "a", 5_000, false, 0);
    carry.cancel(SESSION);
    carry_saved::save(&folder, carry.handled(), 0).unwrap();

    let mut later = CarryOn::default();
    later.set_handled(carry_saved::load(&folder));
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(later.arm(SESSION, "a", 5_000, false, 0), Armed::No);
    assert_eq!(later.arm(SESSION, "a", 6_000, false, 0), Armed::Yes);
}

#[test]
fn a_limit_handed_on_with_nothing_waiting_is_not_armed_later() {
    let mut carry = CarryOn::default();
    carry.done_with(SessionId(1), "agent", 10_000);
    assert_eq!(carry.arm(SessionId(1), "agent", 10_000, true, 0), Armed::No);
}
