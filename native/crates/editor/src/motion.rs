//! Caret motions: by grapheme cluster, by word, to the ends of lines and the document, and up or down a line.

use crate::buffer::{Buffer, Position};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// The characters Monaco's default word definition does not count as part of a word; whitespace never is.
pub const WORD_SEPARATORS: &str = "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?";

/// One caret movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
    Up,
    Down,
    DocumentStart,
    DocumentEnd,
}

/// Whether a character belongs to a word, for word moves and double-click selection.
pub fn is_word_char(ch: char) -> bool {
    !ch.is_whitespace() && !WORD_SEPARATORS.contains(ch)
}

/// The offset one grapheme cluster to the right. Moving past a line break takes one step onto the next line.
pub fn grapheme_right(buffer: &Buffer, offset: usize) -> usize {
    let position = buffer.position_of(offset);
    let (Some(line_text), Some(start)) =
        (buffer.line(position.line), buffer.line_start(position.line))
    else {
        return offset;
    };
    if position.column >= line_text.chars().count() {
        return if position.line + 1 < buffer.line_count() {
            offset + 1
        } else {
            offset
        };
    }
    let mut column = 0;
    for cluster in line_text.graphemes(true) {
        let width = cluster.chars().count();
        if column + width > position.column {
            return start + column + width;
        }
        column += width;
    }
    offset
}

/// The offset one grapheme cluster to the left. Moving before a line break takes one step onto the previous line.
pub fn grapheme_left(buffer: &Buffer, offset: usize) -> usize {
    let position = buffer.position_of(offset);
    let (Some(line_text), Some(start)) =
        (buffer.line(position.line), buffer.line_start(position.line))
    else {
        return offset;
    };
    if position.column == 0 {
        return offset.saturating_sub(1);
    }
    let mut column = 0;
    for cluster in line_text.graphemes(true) {
        let width = cluster.chars().count();
        if column + width >= position.column {
            return start + column;
        }
        column += width;
    }
    offset
}

/// The offset of the next word end, as Monaco's Ctrl+Right moves: over the separators and whitespace, then over a word.
pub fn word_right(buffer: &Buffer, offset: usize) -> usize {
    let position = buffer.position_of(offset);
    let Some(chars) = line_chars(buffer, position.line) else {
        return offset;
    };
    if position.column >= chars.len() {
        return next_line_start(buffer, position.line, offset);
    }
    let mut index = position.column;
    if !is_word_char(chars[index]) {
        index = skip_while(&chars, index, |ch| !is_word_char(ch));
    }
    index = skip_while(&chars, index, is_word_char);
    offset + (index - position.column)
}

/// The offset of the start of the previous word, as Ctrl+Left moves.
pub fn word_left(buffer: &Buffer, offset: usize) -> usize {
    let position = buffer.position_of(offset);
    let Some(chars) = line_chars(buffer, position.line) else {
        return offset;
    };
    if position.column == 0 {
        return offset.saturating_sub(1);
    }
    let mut index = position.column;
    if !is_word_char(chars[index - 1]) {
        index = skip_back_while(&chars, index, |ch| !is_word_char(ch));
    }
    index = skip_back_while(&chars, index, is_word_char);
    offset - (position.column - index)
}

/// Smart Home: the first non-blank character of the line, or the very start when already there.
pub fn home(buffer: &Buffer, offset: usize) -> usize {
    let position = buffer.position_of(offset);
    let Some(chars) = line_chars(buffer, position.line) else {
        return offset;
    };
    let first_text = chars
        .iter()
        .position(|ch| !ch.is_whitespace())
        .unwrap_or(chars.len());
    let target = if position.column == first_text {
        0
    } else {
        first_text
    };
    buffer.offset_of(Position {
        line: position.line,
        column: target,
    })
}

/// The offset of the column `goal` on the line `delta` lines away, clamped to the buffer's lines and to the line's length.
pub fn vertical(buffer: &Buffer, offset: usize, delta: isize, goal: usize) -> usize {
    let line = buffer.position_of(offset).line;
    let last = buffer.line_count().saturating_sub(1);
    let target = if delta < 0 {
        line.saturating_sub(delta.unsigned_abs())
    } else {
        (line + delta.unsigned_abs()).min(last)
    };
    buffer.offset_of(Position {
        line: target,
        column: goal,
    })
}

fn next_line_start(buffer: &Buffer, line: usize, offset: usize) -> usize {
    if line + 1 < buffer.line_count() {
        offset + 1
    } else {
        offset
    }
}

fn line_chars(buffer: &Buffer, line: usize) -> Option<Vec<char>> {
    buffer.line(line).map(|text| text.chars().collect())
}

fn skip_while(chars: &[char], mut index: usize, keep: impl Fn(char) -> bool) -> usize {
    while index < chars.len() && keep(chars[index]) {
        index += 1;
    }
    index
}

fn skip_back_while(chars: &[char], mut index: usize, keep: impl Fn(char) -> bool) -> usize {
    while index > 0 && keep(chars[index - 1]) {
        index -= 1;
    }
    index
}

/// The run of word characters, or of spaces, or of separators, that holds an offset: the character after the offset, or the one before it at a line's end.
pub fn word_at(buffer: &Buffer, offset: usize) -> Option<Range<usize>> {
    let position = buffer.position_of(offset);
    let chars = line_chars(buffer, position.line)?;
    let index = if position.column < chars.len() {
        position.column
    } else {
        position.column.checked_sub(1)?
    };
    let class = |ch: char| (is_word_char(ch), ch.is_whitespace());
    let target = class(*chars.get(index)?);
    let mut from = index;
    while from > 0 && chars.get(from - 1).is_some_and(|&ch| class(ch) == target) {
        from -= 1;
    }
    let mut to = index + 1;
    while chars.get(to).is_some_and(|&ch| class(ch) == target) {
        to += 1;
    }
    let line_start = buffer.line_start(position.line)?;
    Some(line_start + from..line_start + to)
}
