//! What the editor keeps beside each document between redraws, caught up with the text by reading only what changed.

use super::rows::{wrap_starts, RowMap};
use super::Marks;
use crate::ui::code_layout::{boundaries, TEXT_LEFT};
use dawsha_editor::structure::indent_column;
use dawsha_editor::{Buffer, FindOptions, Language, LineHighlighter, Splice};
use iced::Size;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

/// The most matches find lights and counts.
pub const MATCH_LIMIT: usize = 20_000;

/// Find's matches, or why the pattern cannot run.
pub type Matches = Arc<Result<Vec<Range<usize>>, String>>;

/// How the text is laid out this redraw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Setup {
    pub language: Language,
    pub dark: bool,
    pub font_size: f32,
    pub wrap: bool,
    pub tab: usize,
    pub size: Size,
    /// Room above the first line for what floats over it.
    pub room: f32,
    /// A file too large for the extras that read around the caret.
    pub plain: bool,
    /// Height the sideways scroll bar takes from the text when there is one; none where the bar floats.
    pub lane: f32,
}

/// One row of the screen: the characters `start..end` of a line, as shown.
pub(super) struct Segment {
    pub line: usize,
    pub sub: usize,
    pub start: usize,
    pub end: usize,
    pub shown: String,
    /// The column in `shown` of each boundary from `start` to `end`.
    pub map: Vec<usize>,
}

impl Segment {
    /// The x of a column of the line from the text's left edge, given the edges of `shown`.
    pub fn x(&self, edges: &[f32], column: usize) -> f32 {
        let at = column.clamp(self.start, self.end) - self.start;
        let shown = self.map.get(at).copied().unwrap_or(0);
        edges.get(shown).or(edges.last()).copied().unwrap_or(0.0)
    }
}

/// What is kept of a line: the rows it wraps to, its width in characters and its indent.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Line {
    pub rows: u32,
    pub width: u32,
    /// `BLANK` for a line without text.
    pub indent: u32,
}

pub(super) const BLANK: u32 = u32::MAX;

#[derive(Default)]
pub(super) struct State {
    pub scroll: (f32, f32),
    pub rows: RowMap,
    pub folds: BTreeSet<usize>,
    pub advance: f32,
    pub setup: Option<Setup>,
    pub(super) highlight: Option<((u64, Language, bool), LineHighlighter)>,
    seen: Option<(u64, u64)>,
    pub(super) lines: Vec<Line>,
    /// How many lines have each width, so the longest is known without reading them all.
    widths: BTreeMap<u32, u32>,
    pub(super) shape: Option<(usize, usize)>,
    pub longest: usize,
    pub(super) stale_rows: bool,
    pub(super) followed: Option<(u64, u64, usize, u64)>,
    pub(super) reveal: u64,
    pub(super) composed: Option<String>,
    /// The pointer placed the caret, so the view moves only as far as it must.
    pub by_pointer: bool,
    pub(super) marks: Option<(u64, Arc<Marks>)>,
    pub(super) matches: Option<((u64, u64, String, FindOptions), Matches)>,
}

impl State {
    /// Catches the kept state up with the buffer and the window, then scrolls to the caret if it moved.
    pub fn prepare(&mut self, buffer: &Buffer, caret: usize, setup: Setup) {
        if self.setup != Some(setup) {
            self.advance = boundaries("0000000000", setup.font_size)
                .last()
                .copied()
                .unwrap_or(0.0)
                / 10.0;
        }
        let held_room = self.setup.map_or(setup.room, |held| held.room);
        self.setup = Some(setup);
        let cols = setup.wrap.then(|| {
            let room = setup.size.width - TEXT_LEFT - 16.0;
            (room / self.advance.max(1.0)) as usize
        });
        let shape = (cols.unwrap_or(0), setup.tab);
        let key = (buffer.id(), setup.language, setup.dark);
        let splices = self
            .seen
            .filter(|(id, _)| *id == buffer.id())
            .and_then(|(_, revision)| buffer.splices_since(revision));
        if self.highlight.as_ref().is_none_or(|(held, _)| *held != key) || splices.is_none() {
            let colours = LineHighlighter::new(setup.language, setup.dark, buffer.line_count());
            self.highlight = Some((key, colours));
        }
        if splices.is_none() || self.shape != Some(shape) {
            self.shape = Some(shape);
            self.widths.clear();
            self.lines = vec![Line::default(); buffer.line_count()];
            self.measure(buffer, 0..self.lines.len());
            self.stale_rows = true;
        } else {
            self.apply(buffer, &splices.unwrap_or_default());
        }
        self.seen = Some((buffer.id(), buffer.revision()));
        if self.stale_rows {
            self.lay_rows(buffer);
        }
        if held_room != setup.room && self.scroll.1 > 0.0 {
            self.scroll.1 = (self.scroll.1 + setup.room - held_room).max(0.0);
        }
        self.follow_caret(buffer, caret);
        self.clamp();
    }

    /// Takes the edits since the last redraw, reading only the lines they touched.
    fn apply(&mut self, buffer: &Buffer, splices: &[Splice]) {
        let mut touched: Option<(usize, usize)> = None;
        let mut held = Vec::new();
        for splice in splices {
            if let Some((_, colours)) = &mut self.highlight {
                colours.splice(splice.first, splice.removed, splice.added);
            }
            let end = (splice.first + splice.removed).min(self.lines.len());
            let first = splice.first.min(end);
            for (at, line) in (first..end).zip(&self.lines[first..end]) {
                if line.rows > 0 {
                    held.push((at, line.rows));
                    forget(&mut self.widths, line.width);
                }
            }
            self.lines.splice(
                first..end,
                std::iter::repeat_n(Line::default(), splice.added),
            );
            let grown = |line: usize| (line + splice.added).saturating_sub(splice.removed);
            touched = Some(
                touched.map_or((first, first + splice.added), |(low, high)| {
                    let high = if high > end { grown(high) } else { high };
                    (low.min(first), high.max(first + splice.added))
                }),
            );
            if splice.removed != splice.added {
                self.stale_rows = true;
                self.folds = self
                    .folds
                    .iter()
                    .filter_map(|&line| {
                        if line <= splice.first {
                            Some(line)
                        } else if line < splice.first + splice.removed {
                            None
                        } else {
                            Some(grown(line))
                        }
                    })
                    .collect();
            }
        }
        let Some((low, high)) = touched else {
            return;
        };
        self.measure(buffer, low..high.min(self.lines.len()));
        self.stale_rows |= !self.folds.is_empty()
            || held
                .iter()
                .any(|&(at, rows)| self.lines.get(at).is_none_or(|line| line.rows != rows));
    }

    /// Reads the lines of `range` that are not measured yet.
    fn measure(&mut self, buffer: &Buffer, range: Range<usize>) {
        let (cols, tab) = self.shape.unwrap_or((0, 4));
        for at in range {
            if self.lines[at].rows > 0 {
                continue;
            }
            let text = buffer.line(at).unwrap_or_default();
            let rows = if cols > 0 {
                wrap_starts(&text, tab, cols).len() as u32
            } else {
                1
            };
            let width = text
                .chars()
                .map(|ch| if ch == '\t' { tab } else { 1 })
                .sum::<usize>() as u32;
            let indent = indent_column(&text, tab).map_or(BLANK, |column| column as u32);
            self.lines[at] = Line {
                rows,
                width,
                indent,
            };
            *self.widths.entry(width).or_default() += 1;
        }
        self.longest = if cols > 0 {
            0
        } else {
            self.widths.keys().next_back().copied().unwrap_or(0) as usize
        };
    }

    /// Lays the lines out on rows, leaving out the folded ones.
    pub(super) fn lay_rows(&mut self, buffer: &Buffer) {
        let (cols, tab) = self.shape.unwrap_or((0, 4));
        self.stale_rows = false;
        if cols == 0 && self.folds.is_empty() {
            self.rows = RowMap::plain(self.lines.len());
            return;
        }
        let mut hidden = vec![false; self.lines.len()];
        self.folds.retain(|&line| {
            let Some(end) = dawsha_editor::structure::fold_end(buffer, line, tab) else {
                return false;
            };
            if let Some(range) = hidden.get_mut(line + 1..=end) {
                range.fill(true);
            }
            true
        });
        self.rows =
            RowMap::new(
                self.lines
                    .iter()
                    .zip(hidden)
                    .map(|(line, hidden)| if hidden { 0 } else { line.rows }),
            );
    }
}

fn forget(widths: &mut BTreeMap<u32, u32>, width: u32) {
    if let Some(count) = widths.get_mut(&width) {
        *count -= 1;
        if *count == 0 {
            widths.remove(&width);
        }
    }
}
