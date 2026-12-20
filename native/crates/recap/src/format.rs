//! Short human text for durations and dollar amounts, as the recap and the dashboard show them.

/// `<1m`, `12m`, `1h 05m`, or `2d 3h`; a negative duration counts as nothing.
pub fn format_duration(ms: i64) -> String {
    let minutes = ms.max(0) / 60_000;
    if minutes < 1 {
        return "<1m".to_string();
    }
    if minutes < 60 {
        return format!("{minutes}m");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return format!("{hours}h {:02}m", minutes % 60);
    }
    format!("{}d {}h", hours / 24, hours % 24)
}

/// A dollar amount with two decimals, such as `$1.20`.
pub fn format_usd(value: f64) -> String {
    format!("${value:.2}")
}
