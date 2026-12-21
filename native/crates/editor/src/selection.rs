//! Selections as character offsets: one range per cursor, kept sorted and merged so overlapping cursors become one.

use crate::buffer::{Buffer, Position};
use std::ops::Range;

/// One cursor or range. The head is where the caret sits; the anchor is where the selection started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    /// A caret with no selected text.
    pub fn cursor(offset: usize) -> Self {
        Self {
            anchor: offset,
            head: offset,
        }
    }

    /// The first offset covered.
    pub fn start(&self) -> usize {
        self.anchor.min(self.head)
    }

    /// The offset just past the last character covered.
    pub fn end(&self) -> usize {
        self.anchor.max(self.head)
    }

    /// The covered characters as a range.
    pub fn range(&self) -> Range<usize> {
        self.start()..self.end()
    }

    /// True when the selection is a caret with no selected text.
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// Every cursor of a buffer. The list is never empty and never holds two cursors that cover the same text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selections {
    items: Vec<Selection>,
    primary: usize,
}

impl Selections {
    /// One cursor at an offset.
    pub fn at(offset: usize) -> Self {
        Self::single(Selection::cursor(offset))
    }

    /// One selection.
    pub fn single(selection: Selection) -> Self {
        Self {
            items: vec![selection],
            primary: 0,
        }
    }

    /// Normalises a list: sorts it, merges cursors that overlap, and keeps the primary one (by its index in `items`) selected.
    pub fn from_list(items: Vec<Selection>, primary: usize) -> Self {
        if items.is_empty() {
            return Self::at(0);
        }
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by_key(|&index| (items[index].start(), items[index].end()));
        let mut merged: Vec<Selection> = Vec::new();
        let mut primary_at = 0;
        for index in order {
            let current = items[index];
            match merged.last_mut() {
                Some(last) if overlaps(last, &current) => merge_into(last, current),
                _ => merged.push(current),
            }
            if index == primary {
                primary_at = merged.len().saturating_sub(1);
            }
        }
        Self {
            items: merged,
            primary: primary_at,
        }
    }

    /// Every selection, sorted by position.
    pub fn items(&self) -> &[Selection] {
        &self.items
    }

    /// The primary selection, the one the view scrolls to.
    pub fn primary(&self) -> Selection {
        self.items
            .get(self.primary)
            .copied()
            .unwrap_or(Selection::cursor(0))
    }

    /// The index of the primary selection within `items`.
    pub fn primary_index(&self) -> usize {
        self.primary
    }

    /// The number of selections.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// True when there are no selections, which a value built here never is.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The same cursors with every head and anchor passed through `f`, the primary kept.
    pub fn map(&self, f: impl Fn(Selection) -> Selection) -> Self {
        Self::from_list(
            self.items.iter().map(|&selection| f(selection)).collect(),
            self.primary,
        )
    }
}

/// One selection per line from the line and column of an anchor to those of a head, as a column (box) selection.
/// Lines too short to reach the column get a caret at their end, the way Monaco places them.
pub fn column_selections(buffer: &Buffer, anchor: Position, head: Position) -> Selections {
    let (first, last) = (anchor.line.min(head.line), anchor.line.max(head.line));
    let items: Vec<Selection> = (first..=last)
        .map(|line| {
            let start_column = anchor.column.min(head.column);
            let end_column = anchor.column.max(head.column);
            let from = buffer.offset_of(Position {
                line,
                column: start_column,
            });
            let to = buffer.offset_of(Position {
                line,
                column: end_column,
            });
            if buffer.line_len(line).unwrap_or(0) < start_column {
                Selection::cursor(buffer.line_end(line).unwrap_or(from))
            } else if anchor.column <= head.column {
                Selection {
                    anchor: from,
                    head: to,
                }
            } else {
                Selection {
                    anchor: to,
                    head: from,
                }
            }
        })
        .collect();
    Selections::from_list(items, head.line - first)
}

fn overlaps(last: &Selection, current: &Selection) -> bool {
    current.start() < last.end()
        || (current.is_empty() && last.is_empty() && current.start() == last.start())
}

fn merge_into(last: &mut Selection, current: Selection) {
    let (start, end) = (
        last.start().min(current.start()),
        last.end().max(current.end()),
    );
    *last = if last.head < last.anchor {
        Selection {
            anchor: end,
            head: start,
        }
    } else {
        Selection {
            anchor: start,
            head: end,
        }
    };
}

/// The whole of the line that holds an offset, including its break when it has one.
pub fn line_selection(buffer: &Buffer, offset: usize) -> Selection {
    let line = buffer.position_of(offset).line;
    let start = buffer.line_start(line).unwrap_or(0);
    let end = match buffer.line_start(line + 1) {
        Some(next) => next,
        None => buffer.len_chars(),
    };
    Selection {
        anchor: start,
        head: end,
    }
}
