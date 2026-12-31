use dawsha_accounts::{
    decide_rotation, default_account_settings, pick_next_account, sanitize_account_settings,
    switches_automatically, Account, AccountSettings, LimitEntry, LimitWindow, NearLimit, OpenTabs,
    RotationAction, WindowChoice,
};
use serde_json::json;

const NOW: i64 = 10_000_000;

fn limits(five: f64, week: f64, resets_at: Option<i64>) -> LimitEntry {
    LimitEntry {
        at: NOW - 1000,
        windows: vec![
            LimitWindow {
                key: "five_hour".into(),
                label: "5h".into(),
                percent: five,
                resets_at,
            },
            LimitWindow {
                key: "seven_day".into(),
                label: "7d".into(),
                percent: week,
                resets_at: Some(NOW + 86_400_000),
            },
        ],
    }
}

fn account(id: &str, entry: Option<LimitEntry>) -> Account {
    Account {
        id: id.into(),
        email: format!("{id}@x.com"),
        organization_name: None,
        organization_id: None,
        plan: Some("Max".into()),
        label: String::new(),
        color: "blue".into(),
        enabled: true,
        added_at: 0,
        last_used_at: None,
        limits: entry,
        needs_login: false,
    }
}

fn settings() -> AccountSettings {
    default_account_settings()
}

fn with(patch: impl FnOnce(&mut AccountSettings)) -> AccountSettings {
    let mut value = default_account_settings();
    patch(&mut value);
    value
}

#[test]
fn picks_the_account_with_the_most_room_skipping_the_active_and_paused_ones() {
    let mut paused = account("d", None);
    paused.enabled = false;
    let accounts = [
        account("a", Some(limits(95.0, 0.0, None))),
        account("b", Some(limits(60.0, 0.0, None))),
        account("c", Some(limits(20.0, 0.0, None))),
        paused,
    ];
    let next = pick_next_account(&accounts, Some("a"), &settings(), NOW).expect("a candidate");
    assert_eq!(next.id, "c");
}

#[test]
fn a_disabled_or_refused_account_is_never_picked() {
    let mut refused = account("b", Some(limits(10.0, 0.0, None)));
    refused.needs_login = true;
    let accounts = [account("a", Some(limits(95.0, 0.0, None))), refused];
    assert!(pick_next_account(&accounts, Some("a"), &settings(), NOW).is_none());
}

#[test]
fn switches_in_automatic_mode_and_does_nothing_when_off_or_under_the_threshold() {
    let accounts = [
        account("a", None),
        account("b", Some(limits(10.0, 0.0, None))),
    ];
    let current = limits(91.0, 0.0, None);
    let auto = with(|value| value.near_limit = NearLimit::Auto);
    let off = with(|value| value.near_limit = NearLimit::Off);
    let decision =
        decide_rotation(&accounts, Some("a"), Some(&current), &auto, NOW).expect("switch");
    assert_eq!(decision.action, RotationAction::Switch);
    assert!(decide_rotation(&accounts, Some("a"), Some(&current), &off, NOW).is_none());
    assert!(decide_rotation(
        &accounts,
        Some("a"),
        Some(&limits(85.0, 0.0, None)),
        &settings(),
        NOW
    )
    .is_none());
}

#[test]
fn an_automatic_switch_is_skipped_when_open_tabs_are_set_to_ask() {
    let accounts = [
        account("a", None),
        account("b", Some(limits(10.0, 0.0, None))),
    ];
    let auto = with(|value| value.near_limit = NearLimit::Auto);
    let decision = decide_rotation(
        &accounts,
        Some("a"),
        Some(&limits(95.0, 0.0, None)),
        &auto,
        NOW,
    )
    .expect("decision");
    assert!(!switches_automatically(&auto, &decision));
    let restart = with(|value| {
        value.near_limit = NearLimit::Auto;
        value.open_tabs = OpenTabs::Restart;
    });
    assert!(switches_automatically(&restart, &decision));
}

#[test]
fn settings_clean_bad_values_and_clamp_the_threshold() {
    let cleaned = sanitize_account_settings(
        &json!({"nearLimit": "always", "threshold": 12, "window": "monthly", "openTabs": "restart", "askOnStart": true, "showInTopbar": false}),
    );
    assert_eq!(cleaned.near_limit, NearLimit::Suggest);
    assert_eq!(cleaned.threshold, 50.0);
    assert_eq!(cleaned.window, WindowChoice::Either);
    assert_eq!(cleaned.open_tabs, OpenTabs::Restart);
    assert!(cleaned.ask_on_start);
    assert!(!cleaned.show_in_topbar);
    assert!(cleaned.fetch_limits);
    assert_eq!(
        sanitize_account_settings(&json!({})),
        default_account_settings()
    );
    assert_eq!(
        sanitize_account_settings(&json!({"threshold": 150})).threshold,
        99.0
    );
}
