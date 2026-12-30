//! The few lines that show one session's change beside the other's.

use crate::LocatableEdit;
use std::collections::BTreeSet;

const ROWS_MAX: usize = 30;
const LINE_CHARS: usize = 200;
const WHOLE_BEFORE: usize = 2;
const WHOLE_AFTER: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowMark {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub number: Option<usize>,
    pub text: String,
    pub mark: RowMark,
}

fn row(number: Option<usize>, text: &str, mark: RowMark) -> Row {
    Row {
        number,
        text: text
            .trim_end_matches('\r')
            .chars()
            .take(LINE_CHARS)
            .collect(),
        mark,
    }
}

/// A written file: the part of it around the line that matters.
fn around(file: &[&str], focus: usize, mine: &BTreeSet<usize>) -> Vec<Row> {
    let from = focus.saturating_sub(WHOLE_BEFORE).max(1);
    (from..=focus + WHOLE_AFTER)
        .filter_map(|number| {
            let text = file.get(number - 1)?;
            let mark = if mine.contains(&number) {
                RowMark::Added
            } else {
                RowMark::Same
            };
            Some(row(Some(number), text, mark))
        })
        .collect()
}

/// What `edit` took out and wrote, with the line before and after it. `start` is its first line in the file.
pub fn rows(
    file: Option<&str>,
    edit: &LocatableEdit,
    start: Option<usize>,
    mine: &BTreeSet<usize>,
    shared: &BTreeSet<usize>,
) -> Vec<Row> {
    let Some(change) = &edit.change else {
        return Vec::new();
    };
    let lines: Vec<&str> = file.map(|text| text.lines().collect()).unwrap_or_default();
    let focus = shared.first().or(mine.first()).copied().or(start);
    if change.whole && !lines.is_empty() {
        return around(&lines, focus.unwrap_or(1).max(1), mine);
    }
    // The piece that holds the line in focus, else the first.
    let wanted = focus
        .and_then(|number| lines.get(number.checked_sub(1)?))
        .map(|line| line.trim())
        .filter(|line| !line.is_empty());
    let index = wanted
        .and_then(|wanted| {
            change
                .pieces
                .iter()
                .position(|piece| piece.text.lines().any(|line| line.trim() == wanted))
        })
        .unwrap_or(0);
    let added = change
        .pieces
        .get(index)
        .map_or("", |piece| piece.text.as_str());
    let taken = change.replaced.get(index).map_or("", String::as_str);
    let mut out = Vec::new();
    let before = start.and_then(|start| start.checked_sub(1));
    if let Some(number) = before.filter(|number| *number > 0) {
        if let Some(text) = lines.get(number - 1) {
            out.push(row(Some(number), text, RowMark::Same));
        }
    }
    for (offset, text) in taken.lines().enumerate().take(ROWS_MAX / 2) {
        out.push(row(start.map(|s| s + offset), text, RowMark::Removed));
    }
    let mut count = 0;
    for (offset, text) in added.lines().enumerate().take(ROWS_MAX / 2) {
        out.push(row(start.map(|s| s + offset), text, RowMark::Added));
        count = offset + 1;
    }
    if let Some(number) = start.map(|start| start + count) {
        if let Some(text) = number.checked_sub(1).and_then(|at| lines.get(at)) {
            out.push(row(Some(number), text, RowMark::Same));
        }
    }
    out
}
