//! Words and numbers for usage limit warnings: percentages, reset countdowns and reset clock times.

use crate::limit_warnings::RateLimitWindow;
use chrono::{Local, TimeZone};

const NOT_REPORTED: &str = "Reset time is not reported.";

/// A whole-number percentage, rounded half up like Math.round.
pub fn format_percent(percent: f64) -> String {
    format!("{}%", percent.round())
}

/// The window's name in a sentence: "5-hour", "weekly" or "Opus weekly".
pub fn ring_window_name(window: &RateLimitWindow) -> String {
    match window.key.as_str() {
        "five_hour" => "5-hour".into(),
        "seven_day" => "weekly".into(),
        _ => match &window.family {
            Some(family) => format!("{} weekly", capitalize(family)),
            None => window.label.clone(),
        },
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// "Claude's 5-hour limit is at 84%".
pub fn warning_title(agent_name: &str, window: &RateLimitWindow) -> String {
    format!(
        "{agent_name}'s {} limit is at {}",
        ring_window_name(window),
        format_percent(window.percent)
    )
}

/// The time until a reset as "42m", "1h 12m" or "2d 3h"; None when unknown or already past.
pub fn format_reset_in(resets_at: Option<i64>, now: i64) -> Option<String> {
    let minutes = resets_at?.saturating_sub(now).div_euclid(60_000);
    if minutes < 0 {
        return None;
    }
    if minutes < 60 {
        return Some(format!("{minutes}m"));
    }
    let hours = minutes / 60;
    if hours < 24 {
        return Some(format!("{hours}h {}m", minutes % 60));
    }
    Some(format!("{}d {}h", hours / 24, hours % 24))
}

/// "Resets in 1h 12m. Sessions keep running." The reset part is left out when unknown.
pub fn warning_detail(window: &RateLimitWindow, now: i64) -> String {
    let reset = format_reset_in(window.resets_at, now)
        .map(|reset| format!("Resets in {reset}. "))
        .unwrap_or_default();
    format!("{reset}Sessions keep running.")
}

/// The desktop notification body, with the local reset time. Weekly resets also name the day.
pub fn desktop_warning_text(agent_name: &str, window: &RateLimitWindow) -> String {
    let weekly = window.key == "seven_day";
    let period = if weekly { "weekly" } else { "5-hour" };
    let reset = window
        .resets_at
        .map_or_else(|| NOT_REPORTED.to_owned(), |ms| reset_clause(ms, weekly));
    format!(
        "{agent_name} is at {} of its {period} limit. {reset}",
        format_percent(window.percent)
    )
}

fn reset_clause(ms: i64, weekly: bool) -> String {
    let Some(local) = Local.timestamp_millis_opt(ms).single() else {
        return NOT_REPORTED.into();
    };
    let time = local.format("%H:%M");
    if weekly {
        format!("It resets at {time} on {}.", local.format("%a, %b %-d"))
    } else {
        format!("It resets at {time}.")
    }
}
