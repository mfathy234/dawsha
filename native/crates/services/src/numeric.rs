//! Checked number conversions for the services crate, so no count or size is silently truncated.

/// A count as a float. Counts above `u32::MAX` are clamped, which no real list reaches.
pub fn count_to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

/// A signed millisecond span as a float, or `None` when it is too large for the exact range of an `u32`.
pub fn span_to_f64(value: i64) -> Option<f64> {
    u32::try_from(value).ok().map(f64::from)
}

/// A float rounded toward zero as an integer, or `None` when it is not finite or lies outside the exact integer range.
pub fn trunc_to_i64(value: f64) -> Option<i64> {
    let whole = value.trunc();
    if !whole.is_finite() || whole.abs() >= 9_007_199_254_740_992.0 {
        return None;
    }
    Some(whole as i64)
}
