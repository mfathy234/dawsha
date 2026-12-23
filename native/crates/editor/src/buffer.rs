//! The text of one open file on a rope, addressed by character offsets and by line and column. Lines end only at `\n`, as Monaco splits them.

use ropey::Rope;
use std::borrow::Cow;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

const SPLICE_LOG: usize = 256;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Lines `first..first + removed` of the revision before became `first..first + added`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Splice {
    pub revision: u64,
    pub first: usize,
    pub removed: usize,
    pub added: usize,
}

/// A line and a character column within it, both counted from zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// Replacing the characters `start..end` (offsets before the change) with `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// Why an edit was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    /// The range is outside the buffer or starts after it ends.
    OutOfRange,
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "That edit reaches outside the file, so it was not applied."
        )
    }
}

impl std::error::Error for EditError {}

/// Line breaks in inserted text become `\n`, the only break the buffer holds.
pub fn normalise_inserted(text: &str) -> Cow<'_, str> {
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

/// A rope of text plus the offset at which each line starts, so line queries do not depend on the rope's own break rules.
#[derive(Debug, Clone)]
pub struct Buffer {
    rope: Rope,
    starts: Vec<usize>,
    id: u64,
    revision: u64,
    log: VecDeque<Splice>,
}

impl Buffer {
    /// A buffer holding `text`, whose line breaks must already be `\n`.
    pub fn new(text: &str) -> Self {
        let rope = Rope::from_str(&normalise_inserted(text));
        let starts = line_starts(&rope);
        Self {
            rope,
            starts,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            revision: 0,
            log: VecDeque::new(),
        }
    }

    /// The whole text, with `\n` breaks.
    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    /// Whether the whole text is `other`, without copying it.
    pub fn is(&self, other: &str) -> bool {
        self.rope == *other
    }

    /// The characters `start..end`, or an empty string when the range is outside the buffer.
    pub fn slice(&self, start: usize, end: usize) -> String {
        if start > end || end > self.len_chars() {
            return String::new();
        }
        self.rope.slice(start..end).to_string()
    }

    /// The number of characters in the buffer.
    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    /// The number of lines. An empty file has one; a file ending in a break has an empty last line.
    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// The text of a line without its break, or None when the line does not exist.
    pub fn line(&self, line: usize) -> Option<String> {
        let start = self.line_start(line)?;
        let end = start + self.line_len(line)?;
        Some(self.slice(start, end))
    }

    /// The offset of the first character of a line.
    pub fn line_start(&self, line: usize) -> Option<usize> {
        self.starts.get(line).copied()
    }

    /// The number of characters in a line, not counting its break.
    pub fn line_len(&self, line: usize) -> Option<usize> {
        let start = self.line_start(line)?;
        let end = match self.starts.get(line + 1) {
            Some(next) => next - 1,
            None => self.len_chars(),
        };
        Some(end - start)
    }

    /// The offset of the break that ends a line, or the end of the buffer for the last line.
    pub fn line_end(&self, line: usize) -> Option<usize> {
        Some(self.line_start(line)? + self.line_len(line)?)
    }

    /// The line and column of an offset. Offsets past the end count as the end.
    pub fn position_of(&self, offset: usize) -> Position {
        let offset = offset.min(self.len_chars());
        let line = self
            .starts
            .partition_point(|&start| start <= offset)
            .saturating_sub(1);
        let column = offset - self.starts.get(line).copied().unwrap_or(0);
        Position { line, column }
    }

    /// The offset of a position. A column past the end of its line is clamped to the line's end.
    pub fn offset_of(&self, position: Position) -> usize {
        let line = position.line.min(self.line_count().saturating_sub(1));
        let start = self.starts.get(line).copied().unwrap_or(0);
        start + position.column.min(self.line_len(line).unwrap_or(0))
    }

    /// The byte offset of a character offset.
    pub fn char_to_byte(&self, offset: usize) -> usize {
        self.rope.char_to_byte(offset.min(self.len_chars()))
    }

    /// The character offset of a byte offset that falls on a character boundary.
    pub fn byte_to_char(&self, byte: usize) -> usize {
        self.rope.byte_to_char(byte.min(self.rope.len_bytes()))
    }

    /// The column of a position counted in UTF-16 units, the unit Monaco and the language servers use.
    pub fn utf16_column(&self, position: Position) -> usize {
        let start = self.line_start(position.line).unwrap_or(0);
        self.slice(start, start + position.column)
            .encode_utf16()
            .count()
    }

    /// The character column for a UTF-16 column on a line, clamped to the line.
    pub fn column_from_utf16(&self, line: usize, units: usize) -> usize {
        let text = self.line(line).unwrap_or_default();
        let mut seen = 0;
        for (column, ch) in text.chars().enumerate() {
            if seen >= units {
                return column;
            }
            seen += ch.len_utf16();
        }
        text.chars().count()
    }

    /// Replaces `start..end` with `text`, returning the text that was removed.
    pub fn replace(&mut self, start: usize, end: usize, text: &str) -> Result<String, EditError> {
        if start > end || end > self.len_chars() {
            return Err(EditError::OutOfRange);
        }
        let inserted = normalise_inserted(text);
        let removed = self.slice(start, end);
        let first = self.position_of(start).line;
        self.record(Splice {
            revision: self.revision + 1,
            first,
            removed: self.position_of(end).line - first + 1,
            added: inserted.matches('\n').count() + 1,
        });
        self.rope.remove(start..end);
        self.rope.insert(start, &inserted);
        self.update_starts(start, end, &inserted);
        Ok(removed)
    }

    /// Which buffer this is; a clone keeps it.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Goes up by one with every replacement.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The line splices after `revision`, oldest first, or None when they are no longer all kept.
    pub fn splices_since(&self, revision: u64) -> Option<Vec<Splice>> {
        if revision == self.revision {
            return Some(Vec::new());
        }
        let oldest = self.log.front()?.revision;
        (revision < self.revision && oldest <= revision + 1).then(|| {
            self.log
                .iter()
                .filter(|splice| splice.revision > revision)
                .copied()
                .collect()
        })
    }

    fn record(&mut self, splice: Splice) {
        self.revision = splice.revision;
        if self.log.len() == SPLICE_LOG {
            self.log.pop_front();
        }
        self.log.push_back(splice);
    }

    /// Applies changes given in the coordinates of the buffer before them. They must not overlap; they are applied last first.
    pub fn apply(&mut self, changes: &[Change]) -> Result<(), EditError> {
        let mut ordered: Vec<&Change> = changes.iter().collect();
        ordered.sort_by(|a, b| b.start.cmp(&a.start).then(b.end.cmp(&a.end)));
        for change in ordered {
            self.replace(change.start, change.end, &change.text)?;
        }
        Ok(())
    }

    fn update_starts(&mut self, start: usize, end: usize, inserted: &str) {
        let inserted_len = inserted.chars().count();
        let removed_len = end - start;
        let kept = self.starts.partition_point(|&s| s <= start);
        let tail_from = self.starts.partition_point(|&s| s <= end);
        let mut next: Vec<usize> = self.starts[..kept].to_vec();
        for (index, ch) in inserted.chars().enumerate() {
            if ch == '\n' {
                next.push(start + index + 1);
            }
        }
        for &s in &self.starts[tail_from..] {
            next.push(if inserted_len >= removed_len {
                s + (inserted_len - removed_len)
            } else {
                s - (removed_len - inserted_len)
            });
        }
        self.starts = next;
    }
}

fn line_starts(rope: &Rope) -> Vec<usize> {
    let mut starts = vec![0];
    let mut offset = 0;
    for chunk in rope.chunks() {
        for ch in chunk.chars() {
            offset += 1;
            if ch == '\n' {
                starts.push(offset);
            }
        }
    }
    starts
}
