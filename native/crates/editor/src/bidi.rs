//! Right-to-left lines: the visual order of a line's characters, and the mapping between logical columns and the cells the caret and selection paint in.

use unicode_bidi::ParagraphBidiInfo;

/// Per character of a line: whether its embedding level is right-to-left.
fn rtl_flags(line: &str) -> Vec<bool> {
    // The bidi crate panics on an empty paragraph, and an empty line has nothing right-to-left.
    if line.is_empty() {
        return Vec::new();
    }
    let info = ParagraphBidiInfo::new(line, None);
    let (levels, _) = info.visual_runs(0..line.len());
    line.char_indices()
        .map(|(byte, _)| levels.get(byte).is_some_and(|level| level.is_rtl()))
        .collect()
}

/// True when a line has any right-to-left character.
pub fn has_rtl(line: &str) -> bool {
    rtl_flags(line).iter().any(|&rtl| rtl)
}

/// The character indices of a line in visual order, left to right on screen.
pub fn visual_order(line: &str) -> Vec<usize> {
    let count = line.chars().count();
    if line.is_empty() {
        return Vec::new();
    }
    let info = ParagraphBidiInfo::new(line, None);
    let (levels, runs) = info.visual_runs(0..line.len());
    let char_at_byte: Vec<(usize, usize)> = line
        .char_indices()
        .enumerate()
        .map(|(index, (byte, _))| (byte, index))
        .collect();
    let mut order = Vec::with_capacity(count);
    for run in runs {
        let mut chars: Vec<usize> = char_at_byte
            .iter()
            .filter(|(byte, _)| run.contains(byte))
            .map(|&(_, index)| index)
            .collect();
        let is_rtl = levels.get(run.start).is_some_and(|level| level.is_rtl());
        if is_rtl {
            chars.reverse();
        }
        order.extend(chars);
    }
    if order.len() == count {
        order
    } else {
        (0..count).collect()
    }
}

/// The cell a caret boundary paints at. Boundary `column` sits before the character at `column`; the last boundary sits after the line's last character.
pub fn caret_cell(line: &str, column: usize) -> usize {
    let boundaries = caret_cells(line);
    boundaries
        .get(column.min(boundaries.len().saturating_sub(1)))
        .copied()
        .unwrap_or(0)
}

/// The logical column whose caret boundary paints nearest to a cell, so a click lands where it was drawn.
pub fn column_at_cell(line: &str, cell: usize) -> usize {
    let boundaries = caret_cells(line);
    boundaries
        .iter()
        .enumerate()
        .min_by_key(|(column, &at)| (at.abs_diff(cell), *column))
        .map(|(column, _)| column)
        .unwrap_or(0)
}

/// The cells a selection of characters `start..end` paints, as runs of consecutive cells in visual order.
pub fn selection_cells(line: &str, start: usize, end: usize) -> Vec<std::ops::Range<usize>> {
    let order = visual_order(line);
    let mut cells: Vec<usize> = order
        .iter()
        .enumerate()
        .filter(|(_, &index)| index >= start && index < end)
        .map(|(cell, _)| cell)
        .collect();
    cells.sort_unstable();
    let mut spans: Vec<std::ops::Range<usize>> = Vec::new();
    for cell in cells {
        match spans.last_mut() {
            Some(span) if span.end == cell => span.end = cell + 1,
            _ => spans.push(cell..cell + 1),
        }
    }
    spans
}

fn caret_cells(line: &str) -> Vec<usize> {
    let order = visual_order(line);
    let count = order.len();
    if count == 0 {
        return vec![0];
    }
    let rtl = rtl_flags(line);
    let mut cell_of = vec![0; count];
    for (cell, &index) in order.iter().enumerate() {
        if let Some(slot) = cell_of.get_mut(index) {
            *slot = cell;
        }
    }
    let mut boundaries: Vec<usize> = (0..count)
        .map(|column| {
            let cell = cell_of.get(column).copied().unwrap_or(0);
            if rtl.get(column).copied().unwrap_or(false) {
                cell + 1
            } else {
                cell
            }
        })
        .collect();
    let last_cell = cell_of.get(count - 1).copied().unwrap_or(0);
    let last_rtl = rtl.get(count - 1).copied().unwrap_or(false);
    boundaries.push(if last_rtl { last_cell } else { last_cell + 1 });
    boundaries
}
