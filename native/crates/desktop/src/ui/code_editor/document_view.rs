//! The handle a document keeps to its view: what the app may ask of it between redraws.

use super::view_state::{Matches, State, MATCH_LIMIT};
use super::Marks;
use crate::ui::code_layout::{boundaries, line_height, TEXT_LEFT};
use dawsha_editor::{Buffer, FindOptions};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Where an offset stands inside the editor, and the editor's size.
#[derive(Debug, Clone, Copy)]
pub struct CaretAt {
    pub x: f32,
    pub top: f32,
    pub line: f32,
    pub editor: iced::Size,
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

    /// Whether two handles are one view.
    pub fn shares(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Asks the next redraw to bring the caret into view even though it did not move.
    pub fn reveal(&self) {
        self.lock().reveal += 1;
    }

    /// The text an input method composed since the last call.
    pub fn take_composed(&self) -> Option<String> {
        self.lock().composed.take()
    }

    pub(super) fn put_composed(&self, text: &str) {
        self.lock()
            .composed
            .get_or_insert_with(String::new)
            .push_str(text);
    }

    /// The scroll position, sideways and down.
    pub fn scroll(&self) -> (f32, f32) {
        self.lock().scroll
    }

    /// The width the up-and-down scroll bar takes; 0 when everything fits.
    pub fn bar_width(&self) -> f32 {
        if self.lock().limits().1 > 0.0 {
            super::widget::BAR
        } else {
            0.0
        }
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

    /// Where the text at an offset stands inside the editor: its left edge and the top of its row.
    pub fn caret_at(&self, buffer: &Buffer, offset: usize) -> Option<CaretAt> {
        let state = self.lock();
        let setup = state.setup?;
        let position = buffer.position_of(offset);
        let segment = state.segment_of(buffer, position);
        let x = segment.x(
            &boundaries(&segment.shown, setup.font_size),
            position.column,
        );
        let height = line_height(setup.font_size);
        let row = state.rows.row_of(position.line) + segment.sub;
        let top = state.top() + row as f32 * height - state.scroll.1;
        Some(CaretAt {
            x: TEXT_LEFT + x - state.scroll.0,
            top,
            line: height,
            editor: setup.size,
        })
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

    /// The marks built for `key`, building them only when the key is new.
    pub fn marks(&self, key: u64, build: impl FnOnce() -> Marks) -> Arc<Marks> {
        if let Some((held, marks)) = &self.lock().marks {
            if *held == key {
                return marks.clone();
            }
        }
        let marks = Arc::new(build());
        self.lock().marks = Some((key, marks.clone()));
        marks
    }
}
