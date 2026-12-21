//! Numbered line diffs using the shared files crate's line matching algorithm.

use dawsha_files::{diff_hunks, split_lines};

/// Diff row kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffType {
    /// A line matched on both sides.
    Same,
    /// A line removed from the left side.
    Delete,
    /// A line added on the right side.
    Add,
}
/// One row in a text diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    /// Kind of change for this row.
    pub kind: DiffType,
    /// Original line text.
    pub line: String,
    /// One-based left line number, if present.
    pub left_number: Option<usize>,
    /// One-based right line number, if present.
    pub right_number: Option<usize>,
}
/// Normalization options for matching lines.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffOptions {
    /// Trim and collapse whitespace before comparing.
    pub ignore_whitespace: bool,
    /// Compare lowercase line text.
    pub ignore_case: bool,
}
/// Diff rows and summary counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffResult {
    /// Ordered diff rows.
    pub lines: Vec<DiffLine>,
    /// Number of added rows.
    pub added: usize,
    /// Number of removed rows.
    pub removed: usize,
    /// Number of unchanged rows.
    pub unchanged: usize,
}

/// Compares two texts line by line, retaining original text in output rows.
pub fn text_diff(left: &str, right: &str, options: DiffOptions) -> DiffResult {
    let a = if left.is_empty() {
        Vec::new()
    } else {
        split_lines(left)
    };
    let b = if right.is_empty() {
        Vec::new()
    } else {
        split_lines(right)
    };
    let norm = |line: &str| {
        let whitespace = if options.ignore_whitespace {
            line.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            line.to_string()
        };
        if options.ignore_case {
            whitespace.to_lowercase()
        } else {
            whitespace
        }
    };
    let na: Vec<String> = a.iter().map(|line| norm(line)).collect();
    let nb: Vec<String> = b.iter().map(|line| norm(line)).collect();
    let hunks = diff_hunks(&na, &nb);
    let mut rows = Vec::new();
    let (mut ai, mut bi) = (0, 0);
    for hunk in hunks {
        while ai < hunk.start {
            rows.push(DiffLine {
                kind: DiffType::Same,
                line: b[bi].clone(),
                left_number: Some(ai + 1),
                right_number: Some(bi + 1),
            });
            ai += 1;
            bi += 1;
        }
        for line in &a[hunk.start..hunk.end] {
            rows.push(DiffLine {
                kind: DiffType::Delete,
                line: line.clone(),
                left_number: Some(ai + 1),
                right_number: None,
            });
            ai += 1;
        }
        for line in hunk.lines {
            rows.push(DiffLine {
                kind: DiffType::Add,
                line,
                left_number: None,
                right_number: Some(bi + 1),
            });
            bi += 1;
        }
    }
    while ai < a.len() {
        rows.push(DiffLine {
            kind: DiffType::Same,
            line: b[bi].clone(),
            left_number: Some(ai + 1),
            right_number: Some(bi + 1),
        });
        ai += 1;
        bi += 1;
    }
    let added = rows.iter().filter(|row| row.kind == DiffType::Add).count();
    let removed = rows
        .iter()
        .filter(|row| row.kind == DiffType::Delete)
        .count();
    let unchanged = rows.len().saturating_sub(added + removed);
    DiffResult {
        lines: rows,
        added,
        removed,
        unchanged,
    }
}
