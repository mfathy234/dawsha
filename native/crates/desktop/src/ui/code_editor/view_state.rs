//! What the editor keeps beside each document between redraws: scroll, folds, colours, the rows and the find matches.

use super::rows::{expand, follow, wrap_starts, RowMap};
use crate::ui::code_layout::{boundaries, column_at_x, line_height, PAD_TOP, TEXT_LEFT};
use dawsha_editor::{Buffer, FindOptions, Language, LineHighlighter, Position};
use iced::Size;
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The most matches find lights and counts.
pub const MATCH_LIMIT: usize = 20_000;
/// The longest one redraw spends colouring lines.
const COLOUR_BUDGET: Duration = Duration::from_millis(8);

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

#[derive(Default)]
pub(super) struct State {
    pub scroll: (f32, f32),
    pub rows: RowMap,
    pub folds: BTreeSet<usize>,
    pub advance: f32,
    pub setup: Option<Setup>,
    highlight: Option<((u64, Language, bool), LineHighlighter)>,
    seen: Option<(u64, u64)>,
    /// Per line: the rows it wraps to and its width in characters.
    lines: Vec<(u32, u32)>,
    shape: Option<(usize, usize)>,
    pub longest: usize,
    stale_rows: bool,
    followed: Option<(u64, u64, usize, u64)>,
    reveal: u64,
    /// The pointer placed the caret, so the view moves only as far as it must.
    pub by_pointer: bool,
    matches: Option<((u64, u64, String, FindOptions), Matches)>,
}

/// The view state of one document.
#[derive(Clone, Default)]
pub struct DocumentView(Arc<Mutex<State>>);

impl std::fmt::Debug for DocumentView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DocumentView")
    }
}

impl DocumentView {
    pub(super) fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks the next redraw to bring the caret into view even though it did not move.
    pub fn reveal(&self) {
        self.lock().reveal += 1;
    }

    /// The scroll position, sideways and down.
    pub fn scroll(&self) -> (f32, f32) {
        self.lock().scroll
    }

    /// The rows that fit on screen.
    pub fn page_rows(&self) -> Option<usize> {
        let setup = self.lock().setup?;
        let rows = (setup.size.height / line_height(setup.font_size)) as usize;
        (rows > 0).then_some(rows)
    }

    /// True when a line is folded away.
    pub fn hidden(&self, line: usize) -> bool {
        self.lock().rows.hidden(line)
    }

    /// Folds or unfolds the block under a line.
    pub fn set_fold(&self, buffer: &Buffer, line: usize, folded: bool) {
        let mut state = self.lock();
        let tab = state.setup.map_or(4, |setup| setup.tab);
        let header = if folded {
            dawsha_editor::structure::enclosing_fold(buffer, line, tab, |at| {
                !state.folds.contains(&at)
            })
        } else {
            Some(line)
        };
        if let Some(header) = header {
            state.stale_rows |= if folded {
                state.folds.insert(header)
            } else {
                state.folds.remove(&header)
            };
        }
    }

    /// The offset `delta` rows above or below, keeping the distance from the left edge; used when lines wrap.
    pub fn row_move(&self, buffer: &Buffer, offset: usize, delta: isize) -> Option<usize> {
        let state = self.lock();
        let setup = state.setup.filter(|setup| setup.wrap)?;
        let position = buffer.position_of(offset);
        let segment = state.segment_of(buffer, position);
        let edges = boundaries(&segment.shown, setup.font_size);
        let x = segment.x(&edges, position.column);
        let row = state.rows.row_of(position.line) + segment.sub;
        let target = row.saturating_add_signed(delta);
        if target >= state.rows.total() || (delta < 0 && row == 0) {
            return None;
        }
        Some(buffer.offset_of(state.position_on(buffer, target, x)))
    }

    /// Find's matches in the buffer, searched once for each text, query and switches.
    pub fn matches(&self, buffer: &Buffer, query: &str, options: FindOptions) -> Matches {
        let key = (buffer.id(), buffer.revision(), query.to_string(), options);
        let mut state = self.lock();
        if let Some((held, matches)) = &state.matches {
            if *held == key {
                return matches.clone();
            }
        }
        let found: Matches = Arc::new(
            dawsha_editor::find_bounded(buffer, query, options, MATCH_LIMIT)
                .map_err(|error| error.to_string()),
        );
        state.matches = Some((key, found.clone()));
        found
    }
}

impl State {
    /// Find's matches when they were searched for this text already.
    pub fn cached_matches(&self, buffer: &Buffer, query: &str, options: FindOptions) -> Matches {
        match &self.matches {
            Some(((id, revision, held, switches), found))
                if *id == buffer.id()
                    && *revision == buffer.revision()
                    && held == query
                    && *switches == options =>
            {
                found.clone()
            }
            _ => Arc::new(
                dawsha_editor::find_bounded(buffer, query, options, MATCH_LIMIT)
                    .map_err(|error| error.to_string()),
            ),
        }
    }

    /// Catches the kept state up with the buffer and the window, then scrolls to the caret if it moved.
    pub fn prepare(&mut self, buffer: &Buffer, caret: usize, setup: Setup) {
        let changed_setup = self.setup != Some(setup);
        if changed_setup {
            self.advance = boundaries("0000000000", setup.font_size)
                .last()
                .copied()
                .unwrap_or(0.0)
                / 10.0;
        }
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
        let remeasure = splices.is_none() || self.shape != Some(shape);
        for splice in splices.unwrap_or_default() {
            if let Some((_, colours)) = &mut self.highlight {
                colours.splice(splice.first, splice.removed, splice.added);
            }
            let end = (splice.first + splice.removed).min(self.lines.len());
            let first = splice.first.min(end);
            self.lines
                .splice(first..end, std::iter::repeat_n((0, 0), splice.added));
            self.folds = self
                .folds
                .iter()
                .filter_map(|&line| {
                    if line <= splice.first {
                        Some(line)
                    } else if line < splice.first + splice.removed {
                        None
                    } else {
                        Some(line + splice.added - splice.removed)
                    }
                })
                .collect();
            self.stale_rows = true;
        }
        if remeasure {
            self.lines = vec![(0, 0); buffer.line_count()];
            self.shape = Some(shape);
            self.stale_rows = true;
        }
        self.seen = Some((buffer.id(), buffer.revision()));
        if self.stale_rows {
            self.measure(buffer, cols, setup.tab);
        }
        self.follow_caret(buffer, caret);
        self.clamp();
    }

    fn measure(&mut self, buffer: &Buffer, cols: Option<usize>, tab: usize) {
        for (line, held) in self.lines.iter_mut().enumerate() {
            if held.0 == 0 {
                let text = buffer.line(line).unwrap_or_default();
                let rows = cols.map_or(1, |cols| wrap_starts(&text, tab, cols).len());
                let width = text
                    .chars()
                    .map(|ch| if ch == '\t' { tab } else { 1 })
                    .sum::<usize>();
                *held = (rows as u32, width as u32);
            }
        }
        self.longest = if cols.is_some() {
            0
        } else {
            self.lines.iter().map(|line| line.1).max().unwrap_or(0) as usize
        };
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
        self.rows = RowMap::new(
            self.lines
                .iter()
                .zip(hidden)
                .map(|(line, hidden)| if hidden { 0 } else { line.0 }),
        );
        self.stale_rows = false;
    }

    fn follow_caret(&mut self, buffer: &Buffer, caret: usize) {
        let Some(setup) = self.setup.filter(|setup| setup.size.height > 0.0) else {
            return;
        };
        let key = (buffer.id(), buffer.revision(), caret, self.reveal);
        if self.followed == Some(key) {
            return;
        }
        self.followed = Some(key);
        let position = buffer.position_of(caret);
        if self.rows.hidden(position.line) {
            let tab = setup.tab;
            self.folds.retain(|&line| {
                line >= position.line
                    || dawsha_editor::structure::fold_end(buffer, line, tab)
                        .is_none_or(|end| end < position.line)
            });
            self.measure(
                buffer,
                self.shape.and_then(|s| (s.0 > 0).then_some(s.0)),
                tab,
            );
        }
        let height = line_height(setup.font_size);
        let segment = self.segment_of(buffer, position);
        let room = if std::mem::take(&mut self.by_pointer) {
            0.0
        } else {
            1.0
        };
        let row = self.rows.row_of(position.line) + segment.sub;
        let (max_x, max_y) = self.limits();
        self.scroll.1 = follow(
            self.scroll.1,
            setup.size.height,
            PAD_TOP + row as f32 * height,
            height,
            height * 3.0 * room,
            max_y,
        );
        let x = segment.x(
            &boundaries(&segment.shown, setup.font_size),
            position.column,
        );
        self.scroll.0 = if x <= self.advance * 4.0 {
            0.0
        } else {
            follow(
                self.scroll.0,
                setup.size.width - TEXT_LEFT,
                x,
                2.0,
                self.advance * 4.0 * room,
                max_x.max(x + 32.0 - (setup.size.width - TEXT_LEFT)),
            )
        };
    }

    /// The furthest the text scrolls, sideways and down.
    pub fn limits(&self) -> (f32, f32) {
        let Some(setup) = self.setup else {
            return (0.0, 0.0);
        };
        let height = line_height(setup.font_size);
        let width = self.longest as f32 * self.advance + 32.0;
        (
            (width - (setup.size.width - TEXT_LEFT)).max(0.0),
            (PAD_TOP * 2.0 + self.rows.total() as f32 * height - setup.size.height).max(0.0),
        )
    }

    pub fn clamp(&mut self) {
        let (x, y) = self.limits();
        let slack = if x > 0.0 { x } else { 0.0 };
        self.scroll = (self.scroll.0.clamp(0.0, slack), self.scroll.1.clamp(0.0, y));
    }

    fn cut(&self, line: usize, text: &str, sub: usize) -> Segment {
        let (tab, cols) = self.shape.map_or((4, 0), |(cols, tab)| (tab, cols));
        let count = text.chars().count();
        let starts = if cols > 0 {
            wrap_starts(text, tab, cols)
        } else {
            vec![0]
        };
        let sub = sub.min(starts.len().saturating_sub(1));
        let start = starts.get(sub).copied().unwrap_or(0);
        let end = starts.get(sub + 1).copied().unwrap_or(count);
        let (shown, map) = expand(text, tab);
        let base = map.get(start).copied().unwrap_or(0);
        let upto = map.get(end).copied().unwrap_or(base);
        Segment {
            line,
            sub,
            start,
            end,
            shown: shown.chars().skip(base).take(upto - base).collect(),
            map: map
                .get(start..=end)
                .unwrap_or_default()
                .iter()
                .map(|column| column - base)
                .collect(),
        }
    }

    pub fn segment(&self, buffer: &Buffer, row: usize) -> Segment {
        let (line, sub) = self.rows.line_at(row);
        self.cut(line, &buffer.line(line).unwrap_or_default(), sub)
    }

    fn segment_of(&self, buffer: &Buffer, position: Position) -> Segment {
        let text = buffer.line(position.line).unwrap_or_default();
        let mut segment = self.cut(position.line, &text, 0);
        while position.column >= segment.end && segment.end < text.chars().count() {
            segment = self.cut(position.line, &text, segment.sub + 1);
        }
        segment
    }

    /// The position on a row that is nearest to `x` from the text's left edge.
    pub fn position_on(&self, buffer: &Buffer, row: usize, x: f32) -> Position {
        let segment = self.segment(buffer, row);
        let size = self.setup.map_or(13.0, |setup| setup.font_size);
        let shown = column_at_x(&segment.shown, x.max(0.0), size);
        let at = segment
            .map
            .iter()
            .enumerate()
            .min_by_key(|(_, column)| column.abs_diff(shown))
            .map_or(0, |(at, _)| at);
        Position {
            line: segment.line,
            column: segment.start + at,
        }
    }

    /// The row under a height in the widget.
    pub fn row_at(&self, y: f32) -> usize {
        let size = self.setup.map_or(13.0, |setup| setup.font_size);
        let row = ((y + self.scroll.1 - PAD_TOP) / line_height(size)).max(0.0) as usize;
        row.min(self.rows.total().saturating_sub(1))
    }

    /// Colours the lines up to the bottom of the screen; false when more redraws are needed.
    pub fn colour(&mut self, buffer: &Buffer) -> bool {
        let Some(setup) = self.setup else {
            return true;
        };
        let bottom = self.rows.line_at(self.row_at(setup.size.height)).0 + 1;
        let Some((_, colours)) = &mut self.highlight else {
            return true;
        };
        let start = Instant::now();
        colours.advance(
            bottom,
            |line| buffer.line(line).unwrap_or_default(),
            || start.elapsed() < COLOUR_BUDGET,
        )
    }

    pub fn spans(&self, line: usize) -> &[dawsha_editor::Span] {
        self.highlight
            .as_ref()
            .map_or(&[], |(_, colours)| colours.spans(line))
    }
}
