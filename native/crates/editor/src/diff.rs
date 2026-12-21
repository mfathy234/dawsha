//! Side-by-side and inline diffs of two texts, built on the line diff the three-way merge uses.

use dawsha_files::{diff_hunks, split_lines};

/// What happened to a line between the two texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineChange {
    Same,
    Added,
    Removed,
    Changed,
}

/// One row of a side-by-side view: the base line on the left and the other text's line on the right, each with its 0-based index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideRow {
    pub left: Option<(usize, String)>,
    pub right: Option<(usize, String)>,
    pub change: LineChange,
}

/// One line of an inline view, with the index it has in each text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineLine {
    pub change: LineChange,
    pub base_index: Option<usize>,
    pub other_index: Option<usize>,
    pub text: String,
}

/// Each equal stretch as same rows, and each changed stretch as removed rows then added rows, paired up side by side.
pub fn side_by_side(base: &str, other: &str) -> Vec<SideRow> {
    let (base_lines, other_lines) = (split_lines(base), split_lines(other));
    let mut rows = Vec::new();
    let (mut at_base, mut at_other) = (0, 0);
    for hunk in diff_hunks(&base_lines, &other_lines) {
        push_same(
            &mut rows,
            &base_lines,
            &other_lines,
            at_base,
            at_other,
            hunk.start,
        );
        at_other += hunk.start - at_base;
        let removed = base_lines.get(hunk.start..hunk.end).unwrap_or_default();
        let added = &hunk.lines;
        for index in 0..removed.len().max(added.len()) {
            let left = removed
                .get(index)
                .map(|text| (hunk.start + index, text.clone()));
            let right = added
                .get(index)
                .map(|text| (at_other + index, text.clone()));
            let change = match (&left, &right) {
                (Some(_), Some(_)) => LineChange::Changed,
                (Some(_), None) => LineChange::Removed,
                _ => LineChange::Added,
            };
            rows.push(SideRow {
                left,
                right,
                change,
            });
        }
        at_base = hunk.end;
        at_other += added.len();
    }
    push_same(
        &mut rows,
        &base_lines,
        &other_lines,
        at_base,
        at_other,
        base_lines.len(),
    );
    rows
}

/// The lines of both texts in one list: removed lines from the base, added lines from the other, and equal lines once.
pub fn inline_diff(base: &str, other: &str) -> Vec<InlineLine> {
    let (base_lines, other_lines) = (split_lines(base), split_lines(other));
    let mut lines = Vec::new();
    let (mut at_base, mut at_other) = (0, 0);
    for hunk in diff_hunks(&base_lines, &other_lines) {
        push_equal_inline(&mut lines, &base_lines, at_base, hunk.start, at_other);
        at_other += hunk.start - at_base;
        for (index, text) in base_lines
            .iter()
            .enumerate()
            .take(hunk.end)
            .skip(hunk.start)
        {
            lines.push(InlineLine {
                change: LineChange::Removed,
                base_index: Some(index),
                other_index: None,
                text: text.clone(),
            });
        }
        for (offset, text) in hunk.lines.iter().enumerate() {
            lines.push(InlineLine {
                change: LineChange::Added,
                base_index: None,
                other_index: Some(at_other + offset),
                text: text.clone(),
            });
        }
        at_base = hunk.end;
        at_other += hunk.lines.len();
    }
    push_equal_inline(&mut lines, &base_lines, at_base, base_lines.len(), at_other);
    lines
}

fn push_equal_inline(
    lines: &mut Vec<InlineLine>,
    base: &[String],
    from: usize,
    to: usize,
    other_from: usize,
) {
    for (index, text) in base.iter().enumerate().take(to).skip(from) {
        lines.push(InlineLine {
            change: LineChange::Same,
            base_index: Some(index),
            other_index: Some(other_from + index - from),
            text: text.clone(),
        });
    }
}

fn push_same(
    rows: &mut Vec<SideRow>,
    base: &[String],
    other: &[String],
    from_base: usize,
    from_other: usize,
    to_base: usize,
) {
    for index in from_base..to_base {
        let other_index = from_other + index - from_base;
        let text = base.get(index).cloned().unwrap_or_default();
        let right = other
            .get(other_index)
            .map(|line| (other_index, line.clone()));
        rows.push(SideRow {
            left: Some((index, text)),
            right,
            change: LineChange::Same,
        });
    }
}
