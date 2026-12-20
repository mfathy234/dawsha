//! Limit warning delivery planning: what a check saves and announces, and whether an in-app line or a desktop notice is used.
use dawsha_system::{
    detect_limit_warnings, plan_limit_warnings, LimitDelivery, LimitReading, LimitWarningSettings,
    RateLimitWindow, WarnedWindows,
};

fn read(percent: f64, resets_at: Option<i64>, stale: bool) -> LimitReading {
    LimitReading {
        agent: "claude".into(),
        window: RateLimitWindow {
            key: "five_hour".into(),
            label: "five_hour".into(),
            percent,
            resets_at,
            family: None,
        },
        stale,
    }
}

const RESET: i64 = 5_000_000;

fn settings(warn: bool, notifications: bool) -> LimitWarningSettings {
    LimitWarningSettings {
        warn_usage_limits: warn,
        notifications,
        sound: true,
    }
}

#[test]
fn plans_nothing_when_warnings_are_off_or_nothing_changed() {
    let readings = vec![read(90.0, Some(RESET), false)];
    assert_eq!(
        plan_limit_warnings(
            &settings(false, true),
            &WarnedWindows::new(),
            &readings,
            false,
            0
        ),
        None
    );
    let warned = detect_limit_warnings(&WarnedWindows::new(), &readings).warned;
    assert_eq!(
        plan_limit_warnings(&settings(true, true), &warned, &readings, false, 0),
        None
    );
}

#[test]
fn delivers_an_in_app_line_when_notifications_are_off_or_the_window_is_in_front() {
    let now = 1_000_000;
    let readings = vec![read(84.0, Some(now + 72 * 60_000), false)];
    let plan = plan_limit_warnings(
        &settings(true, false),
        &WarnedWindows::new(),
        &readings,
        false,
        now,
    )
    .expect("plan");
    assert_eq!(
        plan.deliveries,
        vec![LimitDelivery::Toast(
            "Claude's 5-hour limit is at 84%. Resets in 1h 12m. Sessions keep running.".into()
        )]
    );
    let focused = plan_limit_warnings(
        &settings(true, true),
        &WarnedWindows::new(),
        &readings,
        true,
        now,
    )
    .expect("plan");
    assert!(matches!(focused.deliveries[0], LimitDelivery::Toast(_)));
}

#[test]
fn delivers_a_desktop_notification_when_notifications_are_on_and_the_window_is_in_the_background() {
    let readings = vec![read(84.0, None, false)];
    let plan = plan_limit_warnings(
        &settings(true, true),
        &WarnedWindows::new(),
        &readings,
        false,
        0,
    )
    .expect("plan");
    assert_eq!(
        plan.deliveries,
        vec![LimitDelivery::Desktop {
            title: "Dawsha".into(),
            body: "Claude is at 84% of its 5-hour limit. Reset time is not reported.".into(),
            sound: true,
        }]
    );
}
