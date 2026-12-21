//! Reads a speedscope trace file and caps the call tree so its serialized form stays small enough to hand to the window.

use crate::speedscope::{parse_speedscope, FlameData, FlameRow, HotSpot};
use std::path::Path;

/// The size a call tree may serialize to, in bytes.
pub const PAYLOAD_LIMIT: usize = 4 * 1024 * 1024;
const SHRINK_ROUNDS: usize = 8;
const MIN_HOT: usize = 100;

/// Folds the smallest branches away until the serialized tree fits under `limit`, or the rounds run out.
pub fn cap_payload(flame: FlameData, limit: usize) -> FlameData {
    let mut current = flame;
    for _ in 0..SHRINK_ROUNDS {
        if serialized_len(&current) <= limit {
            break;
        }
        let keep = current.rows.len() / 2;
        current = shrink(&current, keep);
    }
    current
}

fn serialized_len(flame: &FlameData) -> usize {
    serde_json::to_string(flame).map_or(usize::MAX, |text| text.len())
}

fn shrink(flame: &FlameData, keep: usize) -> FlameData {
    let mut sorted: Vec<f64> = flame.rows.iter().map(|row| row.2).collect();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let threshold = sorted
        .get(keep.min(sorted.len().saturating_sub(1)))
        .copied()
        .unwrap_or(0.0);
    let mut kept_at: Vec<Option<usize>> = vec![None; flame.rows.len()];
    let mut rows: Vec<FlameRow> = Vec::new();
    for (index, row) in flame.rows.iter().enumerate() {
        let parent_kept = usize::try_from(row.4)
            .ok()
            .and_then(|parent| kept_at.get(parent).copied().flatten());
        if index != 0 && (row.2 <= threshold || parent_kept.is_none()) {
            continue;
        }
        kept_at[index] = Some(rows.len());
        let parent = if index == 0 {
            -1
        } else {
            parent_kept.map_or(0, |at| at as i64)
        };
        rows.push((row.0, row.1, row.2, row.3, parent));
    }
    let hot_count = MIN_HOT.max(keep);
    let hot: Vec<HotSpot> = flame.hot.iter().take(hot_count).cloned().collect();
    FlameData {
        rows,
        hot,
        truncated: true,
        ..flame.clone()
    }
}

/// Reads a speedscope file from disk and returns its capped call tree.
pub fn parse_trace_file(file: &Path) -> Result<FlameData, String> {
    let text = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| error.to_string())?;
    Ok(cap_payload(parse_speedscope(&value), PAYLOAD_LIMIT))
}
