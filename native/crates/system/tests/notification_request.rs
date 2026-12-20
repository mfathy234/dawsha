//! Permission-request notifications, ported from the Electron notification action and request tests.
use dawsha_system::{
    can_answer_notification, clean_notify_request, find_activation_argument, notification_actions,
    parse_notification_activation, should_flash, NotificationAnswer, NotificationPermission,
    NotificationRequests, PermissionPromptTracker,
};
use serde_json::json;

const TOKEN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn permission() -> NotificationPermission {
    NotificationPermission {
        tab_id: "tab-1".into(),
        prompt_id: "instance:1".into(),
    }
}

fn activation(pane: &str, request: &str, allow: bool) -> dawsha_system::NotificationActivation {
    dawsha_system::NotificationActivation {
        pane_id: pane.into(),
        request_id: request.into(),
        allow,
    }
}

#[test]
fn builds_allow_and_deny_links_without_prompt_text_and_round_trips_escaped_pane_ids() {
    let actions = notification_actions("pane & <1>", TOKEN);
    let labels: Vec<&str> = actions.iter().map(|a| a.content.as_str()).collect();
    assert_eq!(labels, vec!["Allow", "Deny"]);
    assert_eq!(
        parse_notification_activation(&actions[0].arguments),
        Some(activation("pane & <1>", TOKEN, true))
    );
    assert_eq!(
        parse_notification_activation(&actions[1].arguments),
        Some(activation("pane & <1>", TOKEN, false))
    );
    assert!(!format!("{actions:?}").contains("npm test"));
}

#[test]
fn rejects_malformed_activations() {
    let bad = [
        format!("https://allow?pane=p&request={TOKEN}"),
        format!("dawsha-action:delete?pane=p&request={TOKEN}"),
        "dawsha-action:allow?pane=p".to_string(),
        format!("dawsha-action:allow?pane=&request={TOKEN}"),
        "dawsha-action:allow?pane=p&request=bad".to_string(),
        format!("dawsha-action:allow?pane=p&pane=q&request={TOKEN}"),
        format!("dawsha-action:allow?pane=p&request={TOKEN}&command=rm"),
        format!("dawsha-action:allow?pane=%00&request={TOKEN}"),
        format!("dawsha-action:allow?pane=p&request={TOKEN}#fragment"),
        format!("dawsha-action://user:pass@allow?pane=p&request={TOKEN}"),
    ];
    for value in bad {
        assert_eq!(parse_notification_activation(&value), None, "{value}");
    }
}

#[test]
fn rejects_an_activation_longer_than_1024_characters() {
    let long = format!(
        "dawsha-action:allow?pane={}&request={TOKEN}",
        "p".repeat(1100)
    );
    assert_eq!(parse_notification_activation(&long), None);
}

#[test]
fn finds_the_activation_argument_among_the_command_line() {
    let argv = vec![
        "Dawsha.exe".to_string(),
        "--hidden".into(),
        "dawsha-action:allow?pane=p&request=x".into(),
    ];
    assert_eq!(
        find_activation_argument(&argv),
        Some("dawsha-action:allow?pane=p&request=x")
    );
    assert_eq!(find_activation_argument(&["Dawsha.exe".to_string()]), None);
}

#[test]
fn only_answers_the_same_tab_and_exact_live_permission_prompt() {
    let answer = NotificationAnswer {
        tab_id: "tab-1".into(),
        prompt_id: "instance:1".into(),
        allow: true,
    };
    assert!(can_answer_notification(
        &answer,
        Some("tab-1"),
        Some("instance:1")
    ));
    assert!(!can_answer_notification(
        &answer,
        Some("tab-2"),
        Some("instance:1")
    ));
    assert!(!can_answer_notification(
        &answer,
        Some("tab-1"),
        Some("instance:2")
    ));
    assert!(!can_answer_notification(&answer, Some("tab-1"), None));
    assert!(!can_answer_notification(&answer, None, Some("instance:1")));
}

#[test]
fn tracks_complete_prompt_lifetimes_including_identical_later_prompts_and_changed_long_prefixes() {
    let prompt = "npm test\nDo you want to run this command?\n1. Yes\n2. No\n";
    let mut tracker = PermissionPromptTracker::new("instance");
    let first = tracker.observe(true, prompt);
    assert_eq!(tracker.observe(true, prompt), first);
    assert_eq!(tracker.observe(false, "Finished"), None);
    assert_ne!(tracker.observe(true, prompt), first);
    let long = format!("prefix{}\n{prompt}", "x".repeat(13000));
    let long_id = tracker.observe(true, &long);
    assert_ne!(
        tracker.observe(true, &long.replace("prefix", "changed")),
        long_id
    );
    tracker.invalidate();
    assert_ne!(tracker.observe(true, &long), long_id);
}

#[test]
fn authorizes_only_a_matching_one_use_capability_and_expires_old_requests() {
    let mut requests = NotificationRequests::new();
    requests.add("p", TOKEN, permission(), 100);
    assert_eq!(requests.take(&activation("other", TOKEN, true), 101), None);
    assert_eq!(
        requests.take(&activation("p", TOKEN, false), 101),
        Some(NotificationAnswer {
            tab_id: "tab-1".into(),
            prompt_id: "instance:1".into(),
            allow: false,
        })
    );
    assert_eq!(requests.take(&activation("p", TOKEN, true), 102), None);
    requests.add("p", TOKEN, permission(), 100);
    assert_eq!(
        requests.take(&activation("p", TOKEN, true), 100 + DAY_MS),
        None
    );
}

#[test]
fn a_new_request_for_a_pane_replaces_its_older_ones_and_the_table_is_capped_at_200() {
    let mut requests = NotificationRequests::new();
    requests.add("p", TOKEN, permission(), 100);
    requests.add("p", "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", permission(), 101);
    assert_eq!(requests.len(), 1);
    for index in 0..250 {
        requests.add(
            &format!("pane-{index}"),
            &format!("{index:032x}"),
            permission(),
            200,
        );
    }
    assert_eq!(requests.len(), 200);
}

#[test]
fn clean_notify_request_keeps_known_fields_and_masks_visible_text() {
    let raw = json!({
        "paneId": "pane-7",
        "title": "Token sk-1234567890abcdef1234",
        "body": "Finished",
        "attribution": "app · Claude Code",
        "sound": true,
        "flash": false,
        "permission": {"tabId": "tab-1", "promptId": "instance:12"}
    });
    let clean = clean_notify_request(&raw, |text| text.replace("sk-", "[masked]"));
    assert_eq!(clean.pane_id, "pane-7");
    assert_eq!(clean.title, "Token [masked]1234567890abcdef1234");
    assert_eq!(clean.attribution.as_deref(), Some("app · Claude Code"));
    assert!(clean.sound);
    assert!(!clean.flash);
    assert_eq!(
        clean.permission,
        Some(permission_with("tab-1", "instance:12"))
    );
}

fn permission_with(tab: &str, prompt: &str) -> NotificationPermission {
    NotificationPermission {
        tab_id: tab.into(),
        prompt_id: prompt.into(),
    }
}

#[test]
fn clean_notify_request_turns_away_malformed_text_and_permissions() {
    let raw = json!({
        "paneId": 7,
        "title": "t".repeat(400),
        "permission": {"tabId": "", "promptId": "instance:1"}
    });
    let clean = clean_notify_request(&raw, |text| text.to_owned());
    assert_eq!(clean.pane_id, "");
    assert_eq!(clean.title.chars().count(), 300);
    assert_eq!(clean.body, "");
    assert_eq!(clean.attribution, None);
    assert!(!clean.sound);
    assert!(clean.flash);
    assert_eq!(clean.permission, None);
    for prompt in ["instance", "a b:1", "instance:x", ":1"] {
        let raw = json!({"permission": {"tabId": "t", "promptId": prompt}});
        assert_eq!(
            clean_notify_request(&raw, str::to_owned).permission,
            None,
            "{prompt}"
        );
    }
}

#[test]
fn flashes_only_a_window_that_is_not_focused_and_was_not_turned_off() {
    assert!(should_flash(false, true));
    assert!(!should_flash(true, true));
    assert!(!should_flash(false, false));
}
