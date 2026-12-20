//! Limit warnings, ported from the Electron limit warning tests, plus the planning step of the monitor.
use chrono::{Local, TimeZone};
use dawsha_system::{
    desktop_warning_text, detect_limit_warnings, limit_readings, newest_limits,
    sanitize_warned_windows, select_claude_limits, warning_detail, warning_title, AgentLimitEntry,
    AgentLimitStore, LimitReading, RateLimitWindow, WarnedWindows, RESET_JUMP_MS,
};
use serde_json::json;

fn win(percent: f64, resets_at: Option<i64>, key: &str) -> RateLimitWindow {
    RateLimitWindow {
        key: key.into(),
        label: key.into(),
        percent,
        resets_at,
        family: None,
    }
}

fn read(percent: f64, resets_at: Option<i64>, stale: bool) -> LimitReading {
    read_key(percent, resets_at, stale, "five_hour")
}

fn read_key(percent: f64, resets_at: Option<i64>, stale: bool, key: &str) -> LimitReading {
    LimitReading {
        agent: "claude".into(),
        window: win(percent, resets_at, key),
        stale,
    }
}

const RESET: i64 = 5_000_000;

fn run(steps: Vec<Vec<LimitReading>>, start: WarnedWindows) -> Vec<usize> {
    let mut warned = start;
    steps
        .iter()
        .map(|readings| {
            let result = detect_limit_warnings(&warned, readings);
            warned = result.warned;
            result.fire.len()
        })
        .collect()
}

#[test]
fn fires_once_when_a_window_rises_across_80_and_stays_quiet_while_it_stays_above() {
    let steps = vec![
        vec![read(60.0, Some(RESET), false)],
        vec![read(79.0, Some(RESET), false)],
        vec![read(80.0, Some(RESET), false)],
        vec![read(84.0, Some(RESET), false)],
        vec![read(94.0, Some(RESET), false)],
        vec![read(95.0, Some(RESET), false)],
        vec![read(99.0, Some(RESET), false)],
    ];
    assert_eq!(run(steps, WarnedWindows::new()), vec![0, 0, 1, 0, 0, 1, 0]);
}

#[test]
fn does_not_re_arm_after_a_dip_that_stays_above_80() {
    let steps = vec![
        vec![read(96.0, Some(RESET), false)],
        vec![read(85.0, Some(RESET), false)],
        vec![read(97.0, Some(RESET), false)],
    ];
    assert_eq!(run(steps, WarnedWindows::new()), vec![1, 0, 0]);
}

#[test]
fn forgets_the_window_when_usage_drops_below_80_so_the_next_rise_warns_again() {
    let steps = vec![
        vec![read(85.0, Some(RESET), false)],
        vec![read(40.0, Some(RESET), false)],
        vec![read(82.0, Some(RESET), false)],
        vec![read(96.0, Some(RESET), false)],
        vec![read(94.0, Some(RESET), false)],
        vec![read(97.0, Some(RESET), false)],
    ];
    assert_eq!(run(steps, WarnedWindows::new()), vec![1, 0, 1, 1, 0, 0]);
}

#[test]
fn re_arms_after_a_drop_below_80_even_when_no_reset_time_is_reported() {
    let steps = vec![
        vec![read(95.0, None, false)],
        vec![read(30.0, None, false)],
        vec![read(96.0, None, false)],
    ];
    assert_eq!(run(steps, WarnedWindows::new()), vec![1, 0, 1]);
    let warned = detect_limit_warnings(&WarnedWindows::new(), &[read(95.0, None, false)]).warned;
    assert!(detect_limit_warnings(&warned, &[read(30.0, None, false)])
        .warned
        .is_empty());
}

#[test]
fn keeps_comparing_reset_times_as_an_extra_reset_signal_while_usage_stays_high() {
    let steps = vec![
        vec![read(90.0, Some(RESET), false)],
        vec![read(91.0, Some(RESET + 5 * 3_600_000), false)],
    ];
    assert_eq!(run(steps, WarnedWindows::new()), vec![1, 1]);
}

#[test]
fn re_arms_when_the_window_resets() {
    let next = RESET + 5 * 3_600_000;
    let steps = vec![
        vec![read(85.0, Some(RESET), false)],
        vec![read(90.0, Some(next), false)],
    ];
    assert_eq!(run(steps, WarnedWindows::new()), vec![1, 1]);
}

#[test]
fn treats_a_small_shift_of_the_reset_time_as_the_same_window() {
    let steps = vec![
        vec![read(85.0, Some(RESET), false)],
        vec![read(86.0, Some(RESET + RESET_JUMP_MS - 1), false)],
    ];
    assert_eq!(run(steps, WarnedWindows::new()), vec![1, 0]);
}

#[test]
fn warns_separately_for_each_window_and_each_agent() {
    let both = vec![
        read(85.0, Some(RESET), false),
        read_key(90.0, Some(6_000_000), false, "seven_day"),
    ];
    assert_eq!(
        run(vec![both.clone(), both], WarnedWindows::new()),
        vec![2, 0]
    );
    let mut codex = read(85.0, Some(RESET), false);
    codex.agent = "codex".into();
    assert_eq!(
        detect_limit_warnings(
            &WarnedWindows::new(),
            &[codex, read(85.0, Some(RESET), false)]
        )
        .fire
        .len(),
        2
    );
}

#[test]
fn warns_on_a_first_reading_already_above_80_unless_the_saved_state_says_it_was_warned() {
    assert_eq!(
        run(
            vec![vec![read(90.0, Some(RESET), false)]],
            WarnedWindows::new()
        ),
        vec![1]
    );
    let saved =
        detect_limit_warnings(&WarnedWindows::new(), &[read(90.0, Some(RESET), false)]).warned;
    assert_eq!(
        run(vec![vec![read(90.0, Some(RESET), false)]], saved),
        vec![0]
    );
}

#[test]
fn emits_one_notice_on_a_jump_past_both_thresholds_and_remembers_both_after_restart() {
    let result = detect_limit_warnings(&WarnedWindows::new(), &[read(98.0, Some(RESET), false)]);
    assert_eq!(result.fire.len(), 1);
    let saved =
        sanitize_warned_windows(&json!({"claude:five_hour": {"resetsAt": RESET, "threshold": 95}}));
    assert_eq!(saved, result.warned);
    assert_eq!(
        run(
            vec![
                vec![read(90.0, Some(RESET), false)],
                vec![read(99.0, Some(RESET), false)]
            ],
            saved
        ),
        vec![0, 0]
    );
}

#[test]
fn keeps_dedupe_when_a_reset_timestamp_temporarily_disappears_and_returns() {
    let steps = vec![
        vec![read(82.0, Some(RESET), false)],
        vec![read(83.0, None, false)],
        vec![read(84.0, Some(RESET), false)],
    ];
    assert_eq!(run(steps, WarnedWindows::new()), vec![1, 0, 0]);
}

#[test]
fn does_not_notify_for_malformed_percentages_or_unsupported_agents_and_windows() {
    let mut shell = read(90.0, Some(RESET), false);
    shell.agent = "shell".into();
    let readings = vec![
        read(f64::NAN, Some(RESET), false),
        read(f64::INFINITY, Some(RESET), false),
        shell,
        read_key(90.0, None, false, "seven_day_opus"),
    ];
    assert!(detect_limit_warnings(&WarnedWindows::new(), &readings)
        .fire
        .is_empty());
}

#[test]
fn never_fires_or_changes_anything_for_stale_data() {
    let result = detect_limit_warnings(&WarnedWindows::new(), &[read(95.0, Some(RESET), true)]);
    assert!(result.fire.is_empty());
    assert!(result.warned.is_empty());
    let warned =
        detect_limit_warnings(&WarnedWindows::new(), &[read(90.0, Some(RESET), false)]).warned;
    assert_eq!(
        detect_limit_warnings(&warned, &[read(10.0, Some(RESET), true)]).warned,
        warned
    );
}

#[test]
fn keeps_the_same_state_when_nothing_changed() {
    let warned =
        detect_limit_warnings(&WarnedWindows::new(), &[read(90.0, Some(RESET), false)]).warned;
    assert_eq!(
        detect_limit_warnings(&warned, &[read(91.0, Some(RESET), false)]).warned,
        warned
    );
    assert!(
        detect_limit_warnings(&WarnedWindows::new(), &[read(10.0, Some(RESET), false)])
            .warned
            .is_empty()
    );
}

#[test]
fn words_the_notification() {
    let now = 1_000_000;
    let window = win(84.0, Some(now + 72 * 60_000), "five_hour");
    assert_eq!(
        warning_title("Claude", &window),
        "Claude's 5-hour limit is at 84%"
    );
    assert_eq!(
        warning_detail(&window, now),
        "Resets in 1h 12m. Sessions keep running."
    );
    assert_eq!(
        warning_detail(&win(84.0, None, "five_hour"), now),
        "Sessions keep running."
    );
}

#[test]
fn formats_a_desktop_warning_with_the_local_reset_time_and_handles_unknown_resets() {
    let reset = Local
        .with_ymd_and_hms(2026, 11, 14, 18, 40, 0)
        .single()
        .expect("local time");
    assert_eq!(
        desktop_warning_text(
            "Claude",
            &win(82.0, Some(reset.timestamp_millis()), "five_hour")
        ),
        "Claude is at 82% of its 5-hour limit. It resets at 18:40."
    );
    assert_eq!(
        desktop_warning_text("Codex", &win(96.0, None, "seven_day")),
        "Codex is at 96% of its weekly limit. Reset time is not reported."
    );
    let weekly = Local
        .with_ymd_and_hms(2026, 11, 14, 18, 40, 0)
        .single()
        .expect("local time");
    assert_eq!(
        desktop_warning_text(
            "Codex",
            &win(96.0, Some(weekly.timestamp_millis()), "seven_day")
        ),
        "Codex is at 96% of its weekly limit. It resets at 18:40 on Sat, Nov 14."
    );
}

#[test]
fn marks_expired_windows_and_old_readings_stale_independently() {
    let now = 10_000_000;
    let store = AgentLimitStore {
        claude: Some(AgentLimitEntry {
            at: now,
            windows: vec![
                win(99.0, Some(now - 1), "five_hour"),
                win(85.0, Some(now + 1000), "seven_day"),
            ],
        }),
        codex: Some(AgentLimitEntry {
            at: now - 31 * 60_000,
            windows: vec![win(90.0, Some(now + 1000), "five_hour")],
        }),
    };
    let readings = limit_readings(&store, now);
    assert_eq!(
        readings.iter().map(|r| r.stale).collect::<Vec<_>>(),
        vec![true, false, true]
    );
    let fired: Vec<String> = detect_limit_warnings(&WarnedWindows::new(), &readings)
        .fire
        .into_iter()
        .map(|r| r.window.key)
        .collect();
    assert_eq!(fired, vec!["seven_day"]);
}

#[test]
fn sanitizes_persisted_dedupe_state_discarding_unrelated_keys_and_malformed_entries() {
    let clean = sanitize_warned_windows(&json!({
        "claude:five_hour": {"resetsAt": null, "threshold": 95},
        "codex:seven_day": {"resetsAt": RESET},
        "claude:seven_day": {"resetsAt": "bad", "threshold": 95},
        "other": {"resetsAt": null}
    }));
    assert_eq!(clean.len(), 2);
    assert_eq!(clean["claude:five_hour"].threshold, 95);
    assert_eq!(clean["codex:seven_day"].resets_at, Some(RESET));
    assert_eq!(clean["codex:seven_day"].threshold, 80);
    assert!(sanitize_warned_windows(&json!(null)).is_empty());
    assert!(sanitize_warned_windows(&json!({
        "claude:five_hour": {"resetsAt": -5},
        "codex:five_hour": {"resetsAt": null, "threshold": 100}
    }))
    .is_empty());
}

#[test]
fn chooses_the_newest_claude_reading_and_keeps_the_saved_one_when_it_is_newer() {
    let live = AgentLimitEntry {
        at: 200,
        windows: vec![win(50.0, None, "five_hour")],
    };
    let saved = AgentLimitEntry {
        at: 100,
        windows: vec![win(40.0, None, "five_hour")],
    };
    assert_eq!(
        select_claude_limits(Some(live.clone()), Some(saved.clone())),
        Some(live.clone())
    );
    let newer_saved = AgentLimitEntry {
        at: 300,
        ..saved.clone()
    };
    assert_eq!(
        select_claude_limits(Some(live), Some(newer_saved.clone())),
        Some(newer_saved.clone())
    );
    assert_eq!(select_claude_limits(None, Some(saved.clone())), Some(saved));
}

#[test]
fn newest_limits_skips_empty_readings_and_keeps_the_first_on_a_tie() {
    let empty = AgentLimitEntry {
        at: 500,
        windows: vec![],
    };
    let first = AgentLimitEntry {
        at: 100,
        windows: vec![win(1.0, None, "five_hour")],
    };
    let second = AgentLimitEntry {
        at: 100,
        windows: vec![win(2.0, None, "five_hour")],
    };
    assert_eq!(
        newest_limits(vec![empty, first.clone(), second]),
        Some(first)
    );
    assert_eq!(newest_limits(Vec::new()), None);
}
