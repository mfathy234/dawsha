//! Highlighting kept beside a document and caught up a few lines at a time: an edit drops only the lines it touched, and the
//! lines after them are kept as soon as the parser reaches them in the state they were parsed in.

use crate::highlight::{Checkpoint, Span, SyntaxHighlighter};
use crate::language::Language;
use std::sync::Arc;

/// Longer lines are shown without colours.
const LONGEST_COLOURED: usize = 20_000;

struct Entry {
    before: Arc<Checkpoint>,
    after: Arc<Checkpoint>,
    spans: Vec<Span>,
}

/// The colours of a document's lines, valid from the top down to [`LineHighlighter::valid`].
pub struct LineHighlighter {
    inner: SyntaxHighlighter,
    start: Arc<Checkpoint>,
    lines: Vec<Option<Entry>>,
    valid: usize,
}

impl LineHighlighter {
    /// Nothing highlighted yet, for a document of `count` lines.
    pub fn new(language: Language, dark: bool, count: usize) -> Self {
        let inner = SyntaxHighlighter::new(language, dark);
        let start = Arc::new(inner.initial());
        Self {
            inner,
            start,
            lines: std::iter::repeat_with(|| None).take(count).collect(),
            valid: 0,
        }
    }

    /// Lines `first..first + removed` became `added` new ones.
    pub fn splice(&mut self, first: usize, removed: usize, added: usize) {
        let first = first.min(self.lines.len());
        let end = (first + removed).min(self.lines.len());
        self.lines
            .splice(first..end, std::iter::repeat_with(|| None).take(added));
        self.valid = self.valid.min(first);
    }

    /// How many lines from the top are up to date.
    pub fn valid(&self) -> usize {
        self.valid
    }

    /// Brings the lines before `until` up to date, asking `more` every few lines whether to go on. False when it stopped early.
    pub fn advance(
        &mut self,
        until: usize,
        line: impl Fn(usize) -> String,
        mut more: impl FnMut() -> bool,
    ) -> bool {
        let until = until.min(self.lines.len());
        let mut parsed = 0;
        while self.valid < until {
            let state = self
                .valid
                .checked_sub(1)
                .and_then(|at| self.lines.get(at))
                .and_then(Option::as_ref)
                .map_or_else(|| self.start.clone(), |entry| entry.after.clone());
            let Some(slot) = self.lines.get_mut(self.valid) else {
                break;
            };
            let kept = slot.as_mut().is_some_and(|entry| {
                let same = Arc::ptr_eq(&entry.before, &state) || entry.before == state;
                if same {
                    entry.before = state.clone();
                }
                same
            });
            if !kept {
                let text = line(self.valid);
                let (spans, next) = if text.len() > LONGEST_COLOURED {
                    (Vec::new(), (*state).clone())
                } else {
                    self.inner.line(&text, (*state).clone())
                };
                let after = if next == *state {
                    state.clone()
                } else {
                    Arc::new(next)
                };
                *slot = Some(Entry {
                    before: state,
                    after,
                    spans,
                });
                parsed += 1;
                if parsed % 64 == 0 && !more() {
                    self.valid += 1;
                    return false;
                }
            }
            self.valid += 1;
        }
        true
    }

    /// The colours of a line; empty while it has none.
    pub fn spans(&self, line: usize) -> &[Span] {
        self.lines
            .get(line)
            .and_then(Option::as_ref)
            .map_or(&[], |entry| entry.spans.as_slice())
    }
}
