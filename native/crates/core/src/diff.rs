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

/// Like [`diff_rows`], but a row also counts as changed when its style runs changed. Returns the
/// changed rows and, in the same order, their runs.
pub fn diff_styled(
    old: (&[String], &[Vec<crate::style::Run>]),
    new: (&[String], &[Vec<crate::style::Run>]),
) -> (Vec<(u16, String)>, Vec<Vec<crate::style::Run>>) {
    let none: &[crate::style::Run] = &[];
    let count = old
        .0
        .len()
        .max(new.0.len())
        .max(old.1.len())
        .max(new.1.len());
    let mut rows = Vec::new();
    let mut styles = Vec::new();
    for i in 0..count {
        let Ok(idx) = u16::try_from(i) else { break };
        let old_text = old.0.get(i).map_or("", String::as_str);
        let new_text = new.0.get(i).map_or("", String::as_str);
        let old_runs = old.1.get(i).map_or(none, Vec::as_slice);
        let new_runs = new.1.get(i).map_or(none, Vec::as_slice);
        if old_text != new_text || old_runs != new_runs {
            rows.push((idx, new_text.to_string()));
            styles.push(new_runs.to_vec());
        }
    }
    (rows, styles)
}
