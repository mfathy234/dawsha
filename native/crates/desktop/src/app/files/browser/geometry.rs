//! Physical child-window bounds derived from logical iced layout coordinates.

use crate::browser::BrowserBounds;

/// Scales and validates one logical browser pane rectangle.
pub(super) fn physical_bounds(bounds: BrowserBounds, scale: f64) -> Option<(i32, i32, u32, u32)> {
    if !crate::browser::valid_browser_bounds(bounds) || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    Some((
        rounded_i32(bounds.x * scale)?,
        rounded_i32(bounds.y * scale)?,
        rounded_u32(bounds.width * scale)?,
        rounded_u32(bounds.height * scale)?,
    ))
}

fn rounded_i32(value: f64) -> Option<i32> {
    if !value.is_finite() || value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
        return None;
    }
    value.round().to_string().parse().ok()
}

fn rounded_u32(value: f64) -> Option<u32> {
    if !value.is_finite() || value < 0.0 || value > f64::from(u32::MAX) {
        return None;
    }
    value.round().to_string().parse().ok()
}
