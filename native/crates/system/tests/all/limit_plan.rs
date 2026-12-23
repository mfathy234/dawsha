//! Limit warning delivery planning: what a check saves and announces, and whether an in-app line or a desktop notice is used.
use dawsha_system::{
    plan_limit_warnings, LimitDelivery, LimitReading, LimitWarningSettings, RateLimitWindow,
    WarnedWindows,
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

fn settings(warn: bool, notifications: bool) -> LimitWarningSettings {
    LimitWarningSettings {
        warn_usage_limits: warn,
        notifications,
        sound: true,
    }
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
