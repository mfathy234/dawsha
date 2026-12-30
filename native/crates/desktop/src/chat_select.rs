//! The chat thread's text selection: where it starts and ends, and the plain text it holds.

use dawsha_chat::markdown::{Block, Inline, List};
use iced::Point;

/// A place in the thread: a row, the row's text block, and a byte in that block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub row: usize,
    pub part: usize,
    pub at: usize,
}

/// What the pointer and the keys do to the selection.
#[derive(Debug, Clone)]
pub enum SelectMsg {
    /// A press on a character, word or block, given as its two ends.
    Press {
        from: Pos,
        to: Pos,
        shift: bool,
        at: Point,
    },
    Drag {
        to: Pos,
        at: Point,
    },
    /// A press that was not on the thread's text.
    Outside,
    Menu(Point),
    Copy,
    /// Add the selection to the active session's quoted replies.
    Quote,
    /// Open the form for a fact, filled with the selection.
    Keep,
}

#[derive(Debug, Default)]
pub struct Select {
    anchor: Option<(Pos, Pos)>,
    head: Option<Pos>,
    /// The thread has the keyboard: its last press was here.
    pub focused: bool,
    /// Where the right-click menu stands in the thread.
    pub menu: Option<Point>,
    /// The end of the selection in the thread, for its action bar.
    pub at: Option<Point>,
}

impl Select {
    /// The two ends in reading order, when something is selected.
    pub fn range(&self) -> Option<(Pos, Pos)> {
        let (first, last) = self.anchor?;
        let head = self.head?;
        let range = if head < first {
            (head, last)
        } else {
            (first, head.max(last))
        };
        (range.0 < range.1).then_some(range)
    }

    pub fn press(&mut self, from: Pos, to: Pos, shift: bool) {
        self.focused = true;
        self.menu = None;
        if shift && self.anchor.is_some() {
            self.head = Some(to);
        } else {
            self.anchor = Some((from, to));
            self.head = Some(to);
        }
    }

    pub fn drag(&mut self, to: Pos) {
        if self.anchor.is_some() {
            self.head = Some(to);
        }
    }

    pub fn all(&mut self, first_row: usize, end_row: usize) {
        let from = Pos {
            row: first_row,
            part: 0,
            at: 0,
        };
        let to = Pos {
            row: end_row,
            part: 0,
            at: 0,
        };
        self.anchor = Some((from, from));
        self.head = Some(to);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// One block of a row's text, as the thread draws it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// What parts it from the block before.
    pub gap: &'static str,
    /// The list marker before it.
    pub mark: String,
    pub text: String,
}

/// The blocks of a message in the order the thread draws them, one for every text it can select.
pub fn parts(blocks: &[Block]) -> Vec<Part> {
    let mut out = Vec::new();
    walk(blocks, &mut out);
    out
}

fn walk(blocks: &[Block], out: &mut Vec<Part>) {
    for block in blocks {
        match block {
            Block::Paragraph(inline) | Block::Heading { inline, .. } => {
                push(out, "\n\n", String::new(), plain(inline));
            }
            Block::Code { text, .. } => push(out, "\n\n", String::new(), text.clone()),
            Block::Quote(inner) => walk(inner, out),
            Block::Rule => {}
            Block::List(found) => list(found, 0, out),
            Block::Table(table) => {
                for (row, cells) in std::iter::once(&table.head).chain(&table.rows).enumerate() {
                    for (column, cell) in cells.iter().enumerate() {
                        let gap = match (row, column) {
                            (0, 0) => "\n\n",
                            (_, 0) => "\n",
                            _ => "\t",
                        };
                        push(out, gap, String::new(), plain(cell));
                    }
                }
            }
        }
    }
}

fn list(found: &List, depth: usize, out: &mut Vec<Part>) {
    let mut number = found.start;
    for (at, item) in found.items.iter().enumerate() {
        let marker = if found.ordered {
            format!("{number}. ")
        } else {
            "• ".to_string()
        };
        number = number.saturating_add(1);
        let gap = if at == 0 && depth == 0 { "\n\n" } else { "\n" };
        let mark = format!("{}{marker}", "  ".repeat(depth));
        push(out, gap, mark, plain(&item.inline));
        for child in &item.children {
            list(child, depth + 1, out);
        }
    }
}

fn push(out: &mut Vec<Part>, gap: &'static str, mark: String, text: String) {
    out.push(Part { gap, mark, text });
}

fn plain(inline: &[Inline]) -> String {
    inline
        .iter()
        .map(|part| match part {
            Inline::Text(text) | Inline::Code(text) | Inline::Link { text, .. } => text.clone(),
            Inline::Bold(inner) | Inline::Italic(inner) => plain(inner),
        })
        .collect()
}

/// The selected text of the rows from `from` to `to`, each row given as its blocks.
pub fn text(from: Pos, to: Pos, mut row: impl FnMut(usize) -> Vec<Part>, rows: usize) -> String {
    let mut out = String::new();
    for at in from.row..=to.row.min(rows.saturating_sub(1)) {
        let mut first = true;
        for (index, part) in row(at).into_iter().enumerate() {
            let here = |pos: Pos| (pos.row, pos.part) == (at, index);
            if (at, index) < (from.row, from.part) || (at, index) > (to.row, to.part) {
                continue;
            }
            let start = if here(from) {
                boundary(&part.text, from.at)
            } else {
                0
            };
            let end = if here(to) {
                boundary(&part.text, to.at)
            } else {
                part.text.len()
            };
            if end <= start {
                continue;
            }
            if !out.is_empty() {
                out.push_str(if first { "\n\n" } else { part.gap });
            }
            if start == 0 {
                out.push_str(&part.mark);
            }
            out.push_str(&part.text[start..end]);
            first = false;
        }
    }
    out
}

/// The nearest character start at or before `at`.
pub fn boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The word, run of spaces or single sign around `at`.
pub fn word(text: &str, at: usize) -> (usize, usize) {
    let at = boundary(text, at);
    let class = |c: char| match c {
        c if c.is_alphanumeric() || c == '_' => 0,
        // Arabic marks ride on their letters.
        '\u{064B}'..='\u{065F}' | '\u{0670}' => 0,
        c if c.is_whitespace() => 1,
        _ => 2,
    };
    let Some(here) = text[at..]
        .chars()
        .next()
        .or_else(|| text.chars().next_back())
    else {
        return (0, 0);
    };
    let wanted = class(here);
    let same = |c: char| wanted != 2 && class(c) == wanted;
    let start = text[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| same(*c))
        .last()
        .map_or(at, |(i, _)| i);
    let mut end = text[at..]
        .char_indices()
        .find(|(_, c)| !same(*c))
        .map_or(text.len(), |(i, _)| at + i);
    if wanted == 2 {
        end = at + here.len_utf8().min(text.len() - at);
    }
    (start, end)
}
