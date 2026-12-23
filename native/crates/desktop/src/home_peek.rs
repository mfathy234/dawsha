//! Home's card peek: the last lines a working session printed, shown under its card. Pure, so the choice of lines is tested
//! without a window.

use crate::pane::Pane;

/// How many lines a card shows.
pub const PREVIEW_LINES: usize = 2;
/// How many screen rows the peek reads before it keeps the last non-empty lines.
pub const READ_ROWS: usize = PREVIEW_LINES * 6;

/// A pane's last `rows` rows as the person reads them, without reading the screen above them.
pub fn reading_tail(pane: &Pane, rows: usize) -> Vec<String> {
    crate::chat_compose::last_rows(&pane.snapshot.lines, rows)
        .iter()
        .map(|line| pane.display_line(line))
        .collect()
}

/// The last non-empty lines at the bottom of a screen, in order, with trailing spaces removed.
pub fn preview_lines(rows: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = crate::chat_compose::last_rows(rows, READ_ROWS)
        .iter()
        .map(|row| row.trim_end().to_string())
        .filter(|row| !row.trim().is_empty())
        .collect();
    let keep = lines.len().saturating_sub(PREVIEW_LINES);
    lines.drain(..keep);
    lines
}
