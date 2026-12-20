//! Number and time text for the side panel, worded and rounded as the Electron app shows them.

/// Token counts: "999", "1.5K", "12K", "1.25M", as the Usage panel writes them.
pub fn format_tokens(value: f64) -> String {
    if value < 1_000.0 {
        return format!("{:.0}", value.round());
    }
    if value < 999_500.0 {
        return if value < 10_000.0 {
            format!("{:.1}K", value / 1_000.0)
        } else {
            format!("{:.0}K", (value / 1_000.0).round())
        };
    }
    let decimals = if value < 10_000_000.0 { 2 } else { 1 };
    format!("{:.*}M", decimals, value / 1_000_000.0)
}

/// Dollars with two decimals: "$2.50".
pub fn format_usd(value: f64) -> String {
    format!("${value:.2}")
}

/// A cost, or the dash the panel shows when none was reported.
pub fn cost_text(value: Option<f64>) -> String {
    value.map_or_else(|| NOT_REPORTED.to_string(), format_usd)
}

/// The dash that stands for a value nobody reported.
pub const NOT_REPORTED: &str = "–";

const MS_PER_MINUTE: i64 = 60_000;
const MINUTES_PER_HOUR: i64 = 60;

/// When a limit window resets, as "Resets in 2h 15m", "Resets in 40m", "Resets now", or a note when no time was reported.
pub fn reset_text(resets_at: Option<i64>, now: i64) -> String {
    let Some(at) = resets_at else {
        return "Reset time not reported".to_string();
    };
    let remaining = at - now;
    if remaining <= 0 {
        return "Resets now".to_string();
    }
    let minutes = (remaining + MS_PER_MINUTE / 2) / MS_PER_MINUTE;
    let minutes = minutes.max(1);
    let hours = minutes / MINUTES_PER_HOUR;
    let rest = minutes % MINUTES_PER_HOUR;
    let span = match (hours, rest) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    };
    format!("Resets in {span}")
}
