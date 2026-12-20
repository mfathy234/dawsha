//! Home's card peek: the last lines a working session printed, shown under its card. Pure, so the choice of lines is tested
//! without a window.

/// How many lines a card shows.
pub const PREVIEW_LINES: usize = 2;
/// How many screen rows the peek reads before it keeps the last non-empty lines.
pub const READ_ROWS: usize = PREVIEW_LINES * 6;

/// The last non-empty lines at the bottom of a screen, in order, with trailing spaces removed.
pub fn preview_lines(rows: &[String]) -> Vec<String> {
    let start = rows.len().saturating_sub(READ_ROWS);
    let mut lines: Vec<String> = rows[start..]
        .iter()
        .map(|row| row.trim_end().to_string())
        .filter(|row| !row.trim().is_empty())
        .collect();
    let keep = lines.len().saturating_sub(PREVIEW_LINES);
    lines.drain(..keep);
    lines
}
