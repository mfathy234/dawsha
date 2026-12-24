//! Whether two cells hold the same value, so an edit back to what was loaded is not a change.
use crate::grid::cell_text;
use crate::types::DbCell;

/// The sign, whole digits and fraction digits of a written number, without padding zeros.
fn exact(text: &str) -> Option<(bool, &str, &str)> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let numeric = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if !numeric(whole) || !numeric(fraction) || (whole.is_empty() && fraction.is_empty()) {
        return None;
    }
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let zero = whole.is_empty() && fraction.is_empty();
    Some((negative && !zero, whole, fraction))
}

/// Compares a typed value with the loaded one the way its column would.
pub(super) fn same(kind: &str, a: &DbCell, b: &DbCell) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || b.is_null() {
        return false;
    }
    match kind {
        "bool" => {
            let truthy = |v: &DbCell| matches!(cell_text(v).as_str(), "true" | "1");
            truthy(a) == truthy(b)
        }
        "int" | "decimal" => {
            let (a, b) = (cell_text(a), cell_text(b));
            exact(&a).map_or(a == b, |value| Some(value) == exact(&b))
        }
        "float" => {
            let n = |v: &DbCell| cell_text(v).parse::<f64>().ok();
            n(a).is_some() && n(a) == n(b)
        }
        _ => cell_text(a) == cell_text(b),
    }
}
