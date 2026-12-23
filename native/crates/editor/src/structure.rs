//! What the shape of the text says: how far a line is indented, which lines fold under it and where a bracket's partner is.

use crate::buffer::Buffer;

/// The most characters a bracket search looks through.
const BRACKET_REACH: usize = 20_000;

/// The column the text of a line starts in, with tabs to the next stop; None for a blank line.
pub fn indent_column(line: &str, tab: usize) -> Option<usize> {
    let tab = tab.max(1);
    let mut column = 0;
    for ch in line.chars() {
        match ch {
            ' ' => column += 1,
            '\t' => column += tab - column % tab,
            _ => return Some(column),
        }
    }
    None
}

/// The last line folded under `line`: the lines below it that are indented further, blank ones between them included.
pub fn fold_end(buffer: &Buffer, line: usize, tab: usize) -> Option<usize> {
    let own = indent_column(&buffer.line(line)?, tab)?;
    let mut last = None;
    for next in line + 1..buffer.line_count() {
        match indent_column(&buffer.line(next)?, tab) {
            Some(indent) if indent > own => last = Some(next),
            Some(_) => break,
            None => {}
        }
    }
    last
}

/// Whether anything folds under a line: the next line with text is indented further.
pub fn foldable(buffer: &Buffer, line: usize, tab: usize) -> bool {
    let indent = |at: usize| buffer.line(at).and_then(|text| indent_column(&text, tab));
    indent(line)
        .zip((line + 1..buffer.line_count()).find_map(indent))
        .is_some_and(|(own, next)| next > own)
}

/// The nearest line at or above `line` whose block holds it and that `wanted` accepts.
pub fn enclosing_fold(
    buffer: &Buffer,
    line: usize,
    tab: usize,
    wanted: impl Fn(usize) -> bool,
) -> Option<usize> {
    let indent = |at: usize| buffer.line(at).and_then(|text| indent_column(&text, tab));
    if foldable(buffer, line, tab) && wanted(line) {
        return Some(line);
    }
    let mut inside = indent(line).unwrap_or(usize::MAX);
    for at in (0..line).rev() {
        let Some(own) = indent(at) else {
            continue;
        };
        if own < inside {
            if wanted(at) {
                return Some(at);
            }
            inside = own;
        }
        if inside == 0 {
            break;
        }
    }
    None
}

/// The offsets of the bracket beside the caret and of its partner.
pub fn bracket_pair(buffer: &Buffer, caret: usize) -> Option<(usize, usize)> {
    const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
    let at = |offset: usize| buffer.slice(offset, offset + 1).chars().next();
    [Some(caret), caret.checked_sub(1)]
        .into_iter()
        .flatten()
        .find_map(|offset| {
            let ch = at(offset)?;
            let (open, close, forward) = PAIRS.iter().find_map(|&(open, close)| {
                (ch == open)
                    .then_some((open, close, true))
                    .or_else(|| (ch == close).then_some((open, close, false)))
            })?;
            let text = if forward {
                buffer.slice(offset, (offset + BRACKET_REACH).min(buffer.len_chars()))
            } else {
                buffer.slice(offset.saturating_sub(BRACKET_REACH), offset + 1)
            };
            let chars: Vec<char> = text.chars().collect();
            let mut depth = 0usize;
            let found = (0..chars.len()).find(|&step| {
                let index = if forward {
                    step
                } else {
                    chars.len() - 1 - step
                };
                let (deeper, shallower) = if forward {
                    (open, close)
                } else {
                    (close, open)
                };
                if chars.get(index) == Some(&deeper) {
                    depth += 1;
                } else if chars.get(index) == Some(&shallower) {
                    depth -= 1;
                }
                depth == 0
            })?;
            Some((
                offset,
                if forward {
                    offset + found
                } else {
                    offset - found
                },
            ))
        })
}
