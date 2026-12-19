//! Diffing logic for terminal rows.

/// Compares two snapshots of terminal lines and returns the indices and content
/// of the rows that changed.
pub fn diff_rows(old: &[String], new: &[String]) -> Vec<(u16, String)> {
    let mut results = Vec::new();
    let max_len = if old.len() > new.len() {
        old.len()
    } else {
        new.len()
    };

    for i in 0..max_len {
        let idx = match u16::try_from(i) {
            Ok(val) => val,
            Err(_) => break,
        };

        let old_row = old.get(idx as usize).map(|s| s.as_str()).unwrap_or("");
        let new_row = new.get(idx as usize).map(|s| s.as_str()).unwrap_or("");

        if old_row != new_row {
            let val = new.get(idx as usize).cloned().unwrap_or_default();
            results.push((idx, val));
        }
    }

    results
}
