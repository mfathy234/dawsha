//! Pipe tables: a header line whose next line is a separator row with the same number of columns.

use super::inline::{parse_inline, Inline};

const COLUMNS_MAX: usize = 24;
const ROWS_MAX: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub align: Vec<Align>,
    pub head: Vec<Vec<Inline>>,
    pub rows: Vec<Vec<Vec<Inline>>>,
}

/// The cells of one table line, split on pipes that are not escaped and not inside `code`.
pub fn split_row(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut code = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            chars.next();
            cell.push('|');
        } else if c == '|' && !code {
            cells.push(std::mem::take(&mut cell));
        } else {
            code ^= c == '`';
            cell.push(c);
        }
    }
    cells.push(cell);
    let mut cells: Vec<String> = cells.iter().map(|cell| cell.trim().to_string()).collect();
    let trimmed = line.trim();
    if trimmed.starts_with('|') {
        cells.remove(0);
    }
    if trimmed.ends_with('|') && !trimmed.ends_with("\\|") {
        cells.pop();
    }
    cells
}

fn separator(line: &str) -> Option<Vec<Align>> {
    if !line.contains('-') {
        return None;
    }
    let cells = split_row(line);
    if cells.is_empty() {
        return None;
    }
    cells
        .iter()
        .map(|cell| {
            let left = cell.starts_with(':');
            let right = cell.ends_with(':');
            let dashes = cell.strip_prefix(':').unwrap_or(cell);
            let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
            let valid = !dashes.is_empty() && dashes.chars().all(|c| c == '-');
            valid.then_some(match (left, right) {
                (true, true) => Align::Center,
                (false, true) => Align::Right,
                _ => Align::Left,
            })
        })
        .collect()
}

pub(super) fn starts_at(lines: &[&str], at: usize) -> bool {
    let (Some(head), Some(next)) = (lines.get(at), lines.get(at + 1)) else {
        return false;
    };
    head.contains('|')
        && separator(next)
            .is_some_and(|align| align.len() <= COLUMNS_MAX && align.len() == split_row(head).len())
}

/// The table at `at`; rows run until a blank line or a line without a pipe. Short rows are padded, long ones cut.
pub(super) fn parse(lines: &[&str], at: usize) -> (Table, usize) {
    let align = separator(lines[at + 1]).unwrap_or_default();
    let head = split_row(lines[at])
        .iter()
        .map(|cell| parse_inline(cell))
        .collect();
    let mut rows = Vec::new();
    let mut next = at + 2;
    while let Some(line) = lines.get(next) {
        if line.trim().is_empty() || !line.contains('|') || rows.len() >= ROWS_MAX {
            break;
        }
        let cells = split_row(line);
        let row = (0..align.len())
            .map(|column| parse_inline(cells.get(column).map_or("", String::as_str)))
            .collect();
        rows.push(row);
        next += 1;
    }
    (Table { align, head, rows }, next)
}
