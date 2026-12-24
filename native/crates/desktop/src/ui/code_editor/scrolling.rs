//! Where things stand on screen: following the caret, the rows under a point, the pinned headers and the colours.

use super::rows::{expand, follow, wrap_starts};
use super::view_state::{Matches, Segment, State, BLANK, MATCH_LIMIT};
use crate::ui::code_layout::{boundaries, column_at_x, line_height, PAD_TOP, TEXT_LEFT};
use dawsha_editor::{Buffer, FindOptions, Position};
use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The most one frame spends colouring lines, whichever editors and passes it is shared between.
const COLOUR_BUDGET: Duration = Duration::from_millis(2);
/// Colouring asked for this soon after a frame's first is part of the same frame.
const FRAME: Duration = Duration::from_millis(8);

thread_local! {
    /// When this frame's colouring began and how much of it is used.
    static COLOURING: Cell<Option<(Instant, Duration)>> = const { Cell::new(None) };
}
/// The most headers pinned at the top.
const STICKY_LINES: usize = 4;
/// The most lines looked through for the headers of a line.
const STICKY_REACH: usize = 20_000;

impl State {
    pub(super) fn follow_caret(&mut self, buffer: &Buffer, caret: usize) {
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
            self.lay_rows(buffer);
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
        let top = PAD_TOP + row as f32 * height;
        self.scroll.1 = follow(
            self.scroll.1,
            setup.size.height - setup.room - self.lane(),
            top,
            height,
            height * 3.0 * room,
            max_y,
        );
        if room > 0.0 {
            let pinned = self.headers(position.line).len().min(STICKY_LINES);
            self.scroll.1 = self.scroll.1.min((top - pinned as f32 * height).max(0.0));
        }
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
        let x = (width - (setup.size.width - TEXT_LEFT)).max(0.0);
        let lane = if x > 0.0 { setup.lane } else { 0.0 };
        let content = self.top() + PAD_TOP + self.rows.total() as f32 * height + lane;
        (x, (content - setup.size.height).max(0.0))
    }

    /// The height at the bottom that belongs to the sideways scroll bar.
    pub fn lane(&self) -> f32 {
        if self.limits().0 > 0.0 {
            self.setup.map_or(0.0, |setup| setup.lane)
        } else {
            0.0
        }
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

    pub(super) fn segment_of(&self, buffer: &Buffer, position: Position) -> Segment {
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
        let row = ((y + self.scroll.1 - self.top()) / line_height(size)).max(0.0) as usize;
        row.min(self.rows.total().saturating_sub(1))
    }

    /// Whether `y` is on the empty ground under the last row.
    pub fn below_text(&self, y: f32) -> bool {
        let size = self.setup.map_or(13.0, |setup| setup.font_size);
        let end = self.rows.total() as f32 * line_height(size);
        y + self.scroll.1 - self.top() >= end
    }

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

    /// Where the first line starts when nothing is scrolled.
    pub fn top(&self) -> f32 {
        PAD_TOP + self.setup.map_or(0.0, |setup| setup.room)
    }

    /// The lines whose blocks hold `line`, outermost first.
    fn headers(&self, line: usize) -> Vec<usize> {
        if self.setup.is_none_or(|setup| setup.plain) {
            return Vec::new();
        }
        let mut inside = self
            .lines
            .get(line..)
            .into_iter()
            .flatten()
            .take(STICKY_REACH)
            .map(|held| held.indent)
            .find(|&indent| indent != BLANK)
            .unwrap_or(0);
        let mut headers = Vec::new();
        for at in (line.saturating_sub(STICKY_REACH)..line.min(self.lines.len())).rev() {
            if inside == 0 {
                break;
            }
            let indent = self.lines[at].indent;
            if indent < inside {
                headers.push(at);
                inside = indent;
            }
        }
        headers.reverse();
        headers
    }

    /// The block headers held at the top while their blocks run under them.
    pub fn sticky(&self) -> Vec<usize> {
        let Some(setup) = self.setup else {
            return Vec::new();
        };
        let height = line_height(setup.font_size);
        let mut held = Vec::new();
        while held.len() < STICKY_LINES {
            let under = self.row_at(setup.room + held.len() as f32 * height + 1.0);
            let headers = self.headers(self.rows.line_at(under).0);
            let Some(&next) = headers.get(held.len()) else {
                break;
            };
            let gone = PAD_TOP + self.rows.row_of(next) as f32 * height
                < self.scroll.1 + held.len() as f32 * height;
            if !gone {
                break;
            }
            held.push(next);
        }
        held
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
        let (frame, used) = COLOURING
            .get()
            .filter(|(frame, _)| start.duration_since(*frame) < FRAME)
            .unwrap_or((start, Duration::ZERO));
        let left = COLOUR_BUDGET.saturating_sub(used);
        // Even with nothing left a pass colours a few lines, so every editor keeps moving.
        let done = colours.advance(
            bottom,
            |line| buffer.line(line).unwrap_or_default(),
            || start.elapsed() < left,
        );
        COLOURING.set(Some((frame, used + start.elapsed())));
        done
    }

    pub fn spans(&self, line: usize) -> &[dawsha_editor::Span] {
        self.highlight
            .as_ref()
            .map_or(&[], |(_, colours)| colours.spans(line))
    }
}
