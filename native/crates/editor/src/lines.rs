//! Whole-line commands: duplicate, move, delete, and toggling a comment with the language's token.

use crate::buffer::{Buffer, Change, Position};
use crate::edit::Edit;
use crate::language::{CommentToken, Language};
use crate::selection::{Selection, Selections};
use std::collections::BTreeSet;

/// Consecutive lines a selection set touches, as inclusive `(first, last)` pairs. A selection that ends at a line's start leaves that line out.
pub fn line_blocks(buffer: &Buffer, selections: &Selections) -> Vec<(usize, usize)> {
    let lines: BTreeSet<usize> = selections
        .items()
        .iter()
        .flat_map(|selection| {
            let from = buffer.position_of(selection.start()).line;
            let to = buffer.position_of(selection.end());
            let last = if to.column == 0 && to.line > from {
                to.line - 1
            } else {
                to.line
            };
            from..=last
        })
        .collect();
    let mut blocks: Vec<(usize, usize)> = Vec::new();
    for line in lines {
        match blocks.last_mut() {
            Some(block) if block.1 + 1 == line => block.1 = line,
            _ => blocks.push((line, line)),
        }
    }
    blocks
}

/// Copies each selected block of lines, below it when `below` is set and above it otherwise. Selections go with the copy below and with the original above.
pub fn duplicate_lines(buffer: &Buffer, selections: &Selections, below: bool) -> Edit {
    let blocks = line_blocks(buffer, selections);
    let mut changes = Vec::new();
    for &(first, last) in &blocks {
        let text = block_text(buffer, first, last);
        if below {
            let at = buffer.line_end(last).unwrap_or(buffer.len_chars());
            changes.push(Change {
                start: at,
                end: at,
                text: format!("\n{text}"),
            });
        } else {
            let at = buffer.line_start(first).unwrap_or(0);
            changes.push(Change {
                start: at,
                end: at,
                text: format!("{text}\n"),
            });
        }
    }
    let shifts: Vec<(usize, usize)> = blocks
        .iter()
        .map(|&(first, last)| (first, last - first + 1))
        .collect();
    let moved = remap_lines(buffer, selections, &changes, |line| {
        line + shift_for(&shifts, line)
    });
    Edit::with_selections(changes, moved)
}

/// Moves each selected block of lines one line up or down, swapping it with the neighbour. A block at the edge stays put.
pub fn move_lines(buffer: &Buffer, selections: &Selections, down: bool) -> Edit {
    let count = buffer.line_count();
    let mut changes = Vec::new();
    let mut moves: Vec<(usize, usize)> = Vec::new();
    for (first, last) in line_blocks(buffer, selections) {
        if down && last + 1 < count {
            let neighbour = block_text(buffer, last + 1, last + 1);
            let block = block_text(buffer, first, last);
            let start = buffer.line_start(first).unwrap_or(0);
            let end = buffer.line_end(last + 1).unwrap_or(buffer.len_chars());
            changes.push(Change {
                start,
                end,
                text: format!("{neighbour}\n{block}"),
            });
            moves.push((first, last));
        } else if !down && first > 0 {
            let neighbour = block_text(buffer, first - 1, first - 1);
            let block = block_text(buffer, first, last);
            let start = buffer.line_start(first - 1).unwrap_or(0);
            let end = buffer.line_end(last).unwrap_or(buffer.len_chars());
            changes.push(Change {
                start,
                end,
                text: format!("{block}\n{neighbour}"),
            });
            moves.push((first, last));
        }
    }
    let moved = remap_lines(buffer, selections, &changes, |line| {
        moved_line(&moves, down, line)
    });
    Edit::with_selections(changes, moved)
}

/// Deletes each selected block of lines with its break. The cursors land at the start of the line that follows.
pub fn delete_lines(buffer: &Buffer, selections: &Selections) -> Edit {
    let total = buffer.line_count();
    let mut changes = Vec::new();
    let mut removed_before = 0;
    let mut cursor_lines = Vec::new();
    for (first, last) in line_blocks(buffer, selections) {
        let (start, end) = if last + 1 < total {
            (
                buffer.line_start(first).unwrap_or(0),
                buffer.line_start(last + 1).unwrap_or(0),
            )
        } else if first > 0 {
            (
                buffer.line_end(first - 1).unwrap_or(0),
                buffer.line_end(last).unwrap_or(0),
            )
        } else {
            (0, buffer.len_chars())
        };
        changes.push(Change {
            start,
            end,
            text: String::new(),
        });
        cursor_lines.push(first - removed_before);
        removed_before += last - first + 1;
    }
    let mut after = buffer.clone();
    if after.apply(&changes).is_err() {
        return Edit::following(selections, Vec::new());
    }
    let last_line = after.line_count().saturating_sub(1);
    let items: Vec<Selection> = cursor_lines
        .into_iter()
        .map(|line| {
            Selection::cursor(after.offset_of(Position {
                line: line.min(last_line),
                column: 0,
            }))
        })
        .collect();
    Edit::with_selections(changes, Selections::from_list(items, 0))
}

/// Adds or removes the language's comment token on the selected lines. Blank lines are left alone.
pub fn toggle_comment(buffer: &Buffer, selections: &Selections, language: Language) -> Edit {
    let Some(token) = language.comment_token() else {
        return Edit::following(selections, Vec::new());
    };
    let texts: Vec<(usize, String)> = line_blocks(buffer, selections)
        .into_iter()
        .flat_map(|(first, last)| first..=last)
        .filter_map(|line| buffer.line(line).map(|text| (line, text)))
        .filter(|(_, text)| !text.trim().is_empty())
        .collect();
    let changes = match token {
        CommentToken::Line(marker) => toggle_line_marker(buffer, &texts, marker),
        CommentToken::Block(open, close) => toggle_block_marker(buffer, &texts, open, close),
    };
    Edit::following(selections, changes)
}

fn toggle_line_marker(buffer: &Buffer, texts: &[(usize, String)], marker: &str) -> Vec<Change> {
    let all_commented = !texts.is_empty()
        && texts
            .iter()
            .all(|(_, text)| text.trim_start().starts_with(marker));
    let mut changes = Vec::new();
    if all_commented {
        for (line, text) in texts {
            let column = indent_width(text);
            let after_marker = text.chars().nth(column + marker.chars().count());
            let extra = usize::from(after_marker == Some(' '));
            let start = buffer.offset_of(Position {
                line: *line,
                column,
            });
            changes.push(Change {
                start,
                end: start + marker.chars().count() + extra,
                text: String::new(),
            });
        }
    } else {
        let column = texts
            .iter()
            .map(|(_, text)| indent_width(text))
            .min()
            .unwrap_or(0);
        for (line, _) in texts {
            let start = buffer.offset_of(Position {
                line: *line,
                column,
            });
            changes.push(Change {
                start,
                end: start,
                text: format!("{marker} "),
            });
        }
    }
    changes
}

fn toggle_block_marker(
    buffer: &Buffer,
    texts: &[(usize, String)],
    open: &str,
    close: &str,
) -> Vec<Change> {
    let all_wrapped = !texts.is_empty()
        && texts
            .iter()
            .all(|(_, text)| text.trim().starts_with(open) && text.trim().ends_with(close));
    let mut changes = Vec::new();
    for (line, text) in texts {
        let column = indent_width(text);
        let start = buffer.offset_of(Position {
            line: *line,
            column,
        });
        let end = buffer.line_end(*line).unwrap_or(start);
        if all_wrapped {
            let open_end = start
                + open.chars().count()
                + usize::from(text.chars().nth(column + open.chars().count()) == Some(' '));
            let trimmed_end = end - trailing_width(text);
            let close_start = trimmed_end
                - close.chars().count()
                - usize::from(
                    text.chars()
                        .rev()
                        .nth(trailing_width(text) + close.chars().count())
                        == Some(' '),
                );
            changes.push(Change {
                start,
                end: open_end,
                text: String::new(),
            });
            changes.push(Change {
                start: close_start,
                end: trimmed_end,
                text: String::new(),
            });
        } else {
            changes.push(Change {
                start,
                end: start,
                text: format!("{open} "),
            });
            changes.push(Change {
                start: end,
                end,
                text: format!(" {close}"),
            });
        }
    }
    changes
}

fn indent_width(text: &str) -> usize {
    text.chars().take_while(|ch| ch.is_whitespace()).count()
}

fn trailing_width(text: &str) -> usize {
    text.chars()
        .rev()
        .take_while(|ch| ch.is_whitespace())
        .count()
}

fn block_text(buffer: &Buffer, first: usize, last: usize) -> String {
    (first..=last)
        .filter_map(|line| buffer.line(line))
        .collect::<Vec<_>>()
        .join("\n")
}

fn shift_for(shifts: &[(usize, usize)], line: usize) -> usize {
    shifts
        .iter()
        .filter(|(first, _)| *first <= line)
        .map(|(_, size)| size)
        .sum()
}

fn moved_line(moves: &[(usize, usize)], down: bool, line: usize) -> usize {
    for &(first, last) in moves {
        if (first..=last).contains(&line) {
            return if down { line + 1 } else { line - 1 };
        }
        if down && line == last + 1 {
            return first;
        }
        if !down && line + 1 == first {
            return last;
        }
    }
    line
}

fn remap_lines(
    buffer: &Buffer,
    selections: &Selections,
    changes: &[Change],
    line_of: impl Fn(usize) -> usize,
) -> Selections {
    let mut next = buffer.clone();
    if next.apply(changes).is_err() {
        return selections.clone();
    }
    let moved: Vec<Selection> = selections
        .items()
        .iter()
        .map(|selection| Selection {
            anchor: remap_offset(buffer, &next, selection.anchor, &line_of),
            head: remap_offset(buffer, &next, selection.head, &line_of),
        })
        .collect();
    Selections::from_list(moved, selections.primary_index())
}

fn remap_offset(
    before: &Buffer,
    after: &Buffer,
    offset: usize,
    line_of: &impl Fn(usize) -> usize,
) -> usize {
    let position = before.position_of(offset);
    after.offset_of(Position {
        line: line_of(position.line),
        column: position.column,
    })
}
