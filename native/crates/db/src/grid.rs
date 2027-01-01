//! Grid rules shared by every result grid: cell text, column widths, sorting and the rows drawn.
use crate::types::DbCell;
use std::cmp::Ordering;

/// Height of one grid row in pixels.
pub const ROW_HEIGHT: f32 = 30.0;
const OVERSCAN: usize = 6;
const SAMPLE_ROWS: usize = 100;
/// Narrowest column when widths come from content.
pub const MIN_COLUMN: f32 = 80.0;
/// Widest column when widths come from content.
pub const MAX_COLUMN: f32 = 320.0;
const CHAR_WIDTH: usize = 8;

/// The text a cell shows and copies as; NULL is empty.
pub fn cell_text(cell: &DbCell) -> String {
    match cell {
        DbCell::Null => String::new(),
        DbCell::String(text) => text.clone(),
        DbCell::Number(n) if n.as_i64().is_none() && n.as_u64().is_none() => {
            // Doubles like 526.3199999999999 read as the decimal that was stored.
            n.as_f64().map_or_else(|| n.to_string(), short_float)
        }
        other => other.to_string(),
    }
}

fn short_float(value: f64) -> String {
    format!("{value:.14e}")
        .parse::<f64>()
        .map_or_else(|_| value.to_string(), |rounded| rounded.to_string())
}

/// The width at which the last column shows its first rows whole. Wide values there use the room beside them.
pub fn last_wants(columns: &[String], rows: &[Vec<DbCell>]) -> f32 {
    let Some(last) = columns.len().checked_sub(1) else {
        return 0.0;
    };
    let longest = rows
        .iter()
        .take(SAMPLE_ROWS)
        .filter_map(|row| row.get(last))
        .map(|cell| cell_text(cell).chars().count())
        .max();
    pixels(longest.unwrap_or(0), 28)
}

fn pixels(chars: usize, extra: usize) -> f32 {
    let total = chars
        .saturating_mul(CHAR_WIDTH)
        .saturating_add(extra)
        .min(2_000);
    f32::from(u16::try_from(total).unwrap_or(2_000))
}

/// Column widths from the header and the first 100 rows, so a later row never reflows the grid.
/// `marks` gives, per column, the characters a header needs beyond its name (type and key).
pub fn column_widths(columns: &[String], rows: &[Vec<DbCell>], marks: &[usize]) -> Vec<f32> {
    columns
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let longest = rows
                .iter()
                .take(SAMPLE_ROWS)
                .map(|row| {
                    row.get(index).map_or(0, |cell| {
                        if cell.is_null() {
                            4
                        } else {
                            cell_text(cell).chars().count()
                        }
                    })
                })
                .fold(name.chars().count(), usize::max);
            let content = pixels(longest, 28).clamp(MIN_COLUMN, MAX_COLUMN);
            match marks.get(index) {
                Some(mark) if *mark > 0 => {
                    content.max(pixels(name.chars().count().saturating_add(*mark), 44))
                }
                _ => content,
            }
        })
        .collect()
}

/// Numbers compare as numbers, everything else as text; NULL sorts last.
pub fn compare_cells(a: &DbCell, b: &DbCell) -> Ordering {
    match (a, b) {
        (DbCell::Null, DbCell::Null) => Ordering::Equal,
        (DbCell::Null, _) => Ordering::Greater,
        (_, DbCell::Null) => Ordering::Less,
        (DbCell::Number(x), DbCell::Number(y)) => x
            .as_f64()
            .partial_cmp(&y.as_f64())
            .unwrap_or(Ordering::Equal),
        _ => cell_text(a)
            .to_lowercase()
            .cmp(&cell_text(b).to_lowercase()),
    }
}

/// The rows that need drawing for a scroll position: the visible window plus a few either side.
pub fn visible_range(scroll: f32, viewport: f32, total: usize) -> (usize, usize) {
    let rows = |pixels: f32| {
        let count = (pixels.max(0.0) / ROW_HEIGHT).floor();
        let mut n = 0_usize;
        let mut left = count.min(1_000_000.0);
        let mut step = 524_288.0_f32;
        let mut unit = 524_288_usize;
        while unit > 0 {
            if left >= step {
                left -= step;
                n += unit;
            }
            step /= 2.0;
            unit /= 2;
        }
        n
    };
    let first = rows(scroll).saturating_sub(OVERSCAN).min(total);
    let last = rows(scroll + viewport)
        .saturating_add(OVERSCAN + 1)
        .min(total);
    (first, last.max(first))
}
