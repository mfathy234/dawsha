//! Account switch suggestions: the settings, how used an account is, which account to move to, and the once-per-window gate.

use crate::usage::LimitEntry;
use crate::vault::Account;
use serde_json::Value;
use std::collections::HashSet;

/// What Dawsha does when the active account nears its limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NearLimit {
    /// Do nothing.
    Off,
    /// Suggest a switch.
    Suggest,
    /// Switch by itself.
    Auto,
}

/// Which limit window the threshold watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowChoice {
    /// The five-hour window.
    FiveHour,
    /// The weekly window.
    SevenDay,
    /// Whichever of the two is higher.
    Either,
}

/// How the next account is picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickBy {
    /// The account with the most room.
    Headroom,
    /// The next account in the list, wrapping around.
    Order,
}

/// What a switch does to open tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenTabs {
    /// Ask first.
    Ask,
    /// Restart the open sessions.
    Restart,
    /// Leave them running.
    Leave,
}

/// Settings > Accounts.
#[derive(Clone, Debug, PartialEq)]
pub struct AccountSettings {
    /// Near-limit behaviour.
    pub near_limit: NearLimit,
    /// Percent of a window at which Dawsha suggests (or makes) a switch.
    pub threshold: f64,
    /// Which window the threshold watches.
    pub window: WindowChoice,
    /// How the next account is picked.
    pub pick_by: PickBy,
    /// What a switch does to open tabs.
    pub open_tabs: OpenTabs,
    /// Whether a new Claude session asks for its account; otherwise it runs on the main one.
    pub ask_on_start: bool,
    /// Whether the switcher button shows on the main screen.
    pub show_in_topbar: bool,
    /// Whether Dawsha asks Anthropic for every saved account's limits.
    pub fetch_limits: bool,
}

/// The defaults: suggest at 90%, watching either window, most room first, ask about open tabs.
pub fn default_account_settings() -> AccountSettings {
    AccountSettings {
        near_limit: NearLimit::Suggest,
        threshold: 90.0,
        window: WindowChoice::Either,
        pick_by: PickBy::Headroom,
        open_tabs: OpenTabs::Ask,
        ask_on_start: false,
        show_in_topbar: true,
        fetch_limits: true,
    }
}

/// Cleans stored account settings: unknown values fall back to the defaults and the threshold is clamped to 50 through 99.
pub fn sanitize_account_settings(value: &Value) -> AccountSettings {
    let defaults = default_account_settings();
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    let flag =
        |key: &str, fallback: bool| value.get(key).and_then(Value::as_bool).unwrap_or(fallback);
    AccountSettings {
        near_limit: match text("nearLimit") {
            Some("off") => NearLimit::Off,
            Some("suggest") => NearLimit::Suggest,
            Some("auto") => NearLimit::Auto,
            _ => defaults.near_limit,
        },
        threshold: value
            .get("threshold")
            .and_then(Value::as_f64)
            .filter(|number| number.is_finite())
            .map_or(defaults.threshold, |number| {
                number.clamp(50.0, 99.0).round()
            }),
        window: match text("window") {
            Some("five_hour") => WindowChoice::FiveHour,
            Some("seven_day") => WindowChoice::SevenDay,
            Some("either") => WindowChoice::Either,
            _ => defaults.window,
        },
        pick_by: match text("pickBy") {
            Some("headroom") => PickBy::Headroom,
            Some("order") => PickBy::Order,
            _ => defaults.pick_by,
        },
        open_tabs: match text("openTabs") {
            Some("ask") => OpenTabs::Ask,
            Some("restart") => OpenTabs::Restart,
            Some("leave") => OpenTabs::Leave,
            _ => defaults.open_tabs,
        },
        ask_on_start: flag("askOnStart", defaults.ask_on_start),
        show_in_topbar: flag("showInTopbar", defaults.show_in_topbar),
        fetch_limits: flag("fetchLimits", defaults.fetch_limits),
    }
}

/// What to call an account in one line: its label, or the email.
pub fn account_name(account: &Account) -> String {
    let label = account.label.trim();
    if label.is_empty() {
        account.email.clone()
    } else {
        label.to_string()
    }
}

fn watched(settings: &AccountSettings) -> &'static [&'static str] {
    match settings.window {
        WindowChoice::FiveHour => &["five_hour"],
        WindowChoice::SevenDay => &["seven_day"],
        WindowChoice::Either => &["five_hour", "seven_day"],
    }
}

/// How used an account is, by the windows the setting watches: the highest percentage among them.
/// A window whose reset time has passed counts as empty, and an account with no reading counts as empty too.
pub fn used_percent(entry: Option<&LimitEntry>, settings: &AccountSettings, now: i64) -> f64 {
    let Some(entry) = entry else {
        return 0.0;
    };
    let keys = watched(settings);
    entry
        .windows
        .iter()
        .filter(|window| keys.contains(&window.key.as_str()) && window.percent.is_finite())
        .filter(|window| window.resets_at.is_none_or(|resets| resets > now))
        .fold(0.0, |used: f64, window| used.max(window.percent))
}

/// The account to move to, or None when none has more room than the threshold allows.
pub fn pick_next_account<'a>(
    accounts: &'a [Account],
    active_id: Option<&str>,
    settings: &AccountSettings,
    now: i64,
) -> Option<&'a Account> {
    let mut candidates: Vec<(usize, &Account, f64)> = accounts
        .iter()
        .enumerate()
        .filter(|(_, account)| {
            account.enabled && !account.needs_login && Some(account.id.as_str()) != active_id
        })
        .map(|(index, account)| {
            (
                index,
                account,
                used_percent(account.limits.as_ref(), settings, now),
            )
        })
        .filter(|(_, _, used)| *used < settings.threshold)
        .collect();
    match settings.pick_by {
        PickBy::Headroom => candidates.sort_by(|a, b| {
            a.2.partial_cmp(&b.2)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.0.cmp(&b.0))
        }),
        PickBy::Order => {
            let len = accounts.len();
            let active_position = accounts
                .iter()
                .position(|account| Some(account.id.as_str()) == active_id)
                .unwrap_or(len.saturating_sub(1));
            candidates.sort_by_key(|(index, _, _)| (index + len - active_position) % len);
        }
    }
    candidates.first().map(|(_, account, _)| *account)
}

/// Whether a suggestion moves the person to another account, and which window and account it is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotationAction {
    /// Tell the person and let them decide.
    Suggest,
    /// Switch now (automatic mode).
    Switch,
}

/// A rotation decision with the sentence the toast shows.
#[derive(Clone, Debug, PartialEq)]
pub struct RotationDecision {
    /// Suggest or switch.
    pub action: RotationAction,
    /// The active account.
    pub from_id: String,
    /// The account to move to.
    pub to_id: String,
    /// The window that reached the threshold.
    pub window_key: String,
    /// Its percentage.
    pub percent: f64,
    /// Its reset time, when known.
    pub resets_at: Option<i64>,
    /// The plain sentence to show.
    pub message: String,
}

/// Whether the active account has reached the threshold, and where to go. Pure: the caller decides how often to ask.
pub fn decide_rotation(
    accounts: &[Account],
    active_id: Option<&str>,
    current: Option<&LimitEntry>,
    settings: &AccountSettings,
    now: i64,
) -> Option<RotationDecision> {
    if settings.near_limit == NearLimit::Off {
        return None;
    }
    let active = accounts
        .iter()
        .find(|account| Some(account.id.as_str()) == active_id)?;
    let keys = watched(settings);
    let mut hot: Option<&crate::usage::LimitWindow> = None;
    for window in current?.windows.iter().filter(|window| {
        keys.contains(&window.key.as_str())
            && window.percent.is_finite()
            && window.resets_at.is_none_or(|resets| resets > now)
    }) {
        if hot.is_none_or(|best| window.percent > best.percent) {
            hot = Some(window);
        }
    }
    let hot = hot.filter(|window| window.percent >= settings.threshold)?;
    let target = pick_next_account(accounts, active_id, settings, now)?;
    let window_name = if hot.key == "five_hour" {
        "5-hour"
    } else {
        "weekly"
    };
    let room = if target.limits.is_some() {
        format!(
            "{}% used",
            used_percent(target.limits.as_ref(), settings, now).round()
        )
    } else {
        "not used yet".to_string()
    };
    let why = match settings.pick_by {
        PickBy::Headroom => "has the most room",
        PickBy::Order => "is next in your list",
    };
    let message = format!(
        "{} is at {}% of its {window_name} limit. {} {why} ({room}).",
        account_name(active),
        hot.percent.round(),
        account_name(target),
    );
    Some(RotationDecision {
        action: if settings.near_limit == NearLimit::Auto {
            RotationAction::Switch
        } else {
            RotationAction::Suggest
        },
        from_id: active.id.clone(),
        to_id: target.id.clone(),
        window_key: hot.key.clone(),
        percent: hot.percent,
        resets_at: hot.resets_at,
        message,
    })
}

/// Whether a decision should be carried out by itself: automatic mode, and open tabs are not set to ask.
pub fn switches_automatically(settings: &AccountSettings, decision: &RotationDecision) -> bool {
    decision.action == RotationAction::Switch && settings.open_tabs != OpenTabs::Ask
}

/// Remembers which suggestions were already made, so one account, window and reset tells the person once.
#[derive(Default)]
pub struct SuggestionGate {
    told: HashSet<String>,
}

impl SuggestionGate {
    /// True the first time a decision's account, window and reset are seen; false after that.
    pub fn admit(&mut self, decision: &RotationDecision) -> bool {
        let reset = decision
            .resets_at
            .map_or_else(String::new, |value| value.to_string());
        self.told.insert(format!(
            "{}:{}:{}",
            decision.from_id, decision.window_key, reset
        ))
    }
}
