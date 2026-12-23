//! The chat's Markdown as blocks: paragraphs, headings, fenced code, lists nested by indent, quotes, tables and rules.
//! Text it does not recognise stays a paragraph, so a reply that is still being written never breaks.

mod inline;
mod table;

pub use inline::{is_web_link, parse_inline, Inline};
pub use table::{split_row, Align, Table};

const QUOTE_DEPTH_MAX: usize = 4;
const TAB: &str = "    ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    pub inline: Vec<Inline>,
    pub children: Vec<List>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    pub ordered: bool,
    /// The number the first item shows, so a list split by a code block keeps counting.
    pub start: u32,
    pub items: Vec<ListItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    Heading {
        level: u8,
        inline: Vec<Inline>,
    },
    Code {
        text: String,
        lang: String,
        /// The closing fence has not arrived, as in a reply still being written.
        unclosed: bool,
    },
    Quote(Vec<Block>),
    Rule,
    List(List),
    Table(Table),
}

/// The blocks of a message.
pub fn parse(text: &str) -> Vec<Block> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    blocks(&lines, 0)
}

fn blocks(lines: &[&str], depth: usize) -> Vec<Block> {
    let mut out = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        if let Some(found) = block_at(lines, at, depth) {
            flush(&mut out, &mut paragraph);
            out.extend(found.0);
            at = found.1;
            continue;
        }
        if line.trim().is_empty() {
            flush(&mut out, &mut paragraph);
        } else {
            paragraph.push(line);
        }
        at += 1;
    }
    flush(&mut out, &mut paragraph);
    out
}

fn flush(out: &mut Vec<Block>, paragraph: &mut Vec<&str>) {
    if !paragraph.is_empty() {
        out.push(Block::Paragraph(parse_inline(&paragraph.join("\n"))));
        paragraph.clear();
    }
}

/// The block that starts at this line and the line after it; None for plain text.
fn block_at(lines: &[&str], at: usize, depth: usize) -> Option<(Vec<Block>, usize)> {
    let line = lines[at];
    if let Some(lang) = fence(line) {
        let (block, next) = read_fence(lines, at, lang);
        return Some((vec![block], next));
    }
    if let Some((level, text)) = heading(line) {
        let inline = parse_inline(text);
        return Some((vec![Block::Heading { level, inline }], at + 1));
    }
    if is_rule(line) {
        return Some((vec![Block::Rule], at + 1));
    }
    if table::starts_at(lines, at) {
        let (found, next) = table::parse(lines, at);
        return Some((vec![Block::Table(found)], next));
    }
    if quoted(line).is_some() && depth < QUOTE_DEPTH_MAX {
        let inner: Vec<&str> = lines[at..].iter().map_while(|line| quoted(line)).collect();
        let next = at + inner.len();
        return Some((vec![Block::Quote(blocks(&inner, depth + 1))], next));
    }
    if entry(line).is_some() {
        let (entries, next) = read_list(lines, at);
        return Some((lists(&entries), next));
    }
    None
}

fn fence(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix("```")?.trim_start();
    Some(
        rest.chars()
            .take_while(|c| c.is_alphanumeric() || "_+#.-".contains(*c))
            .collect(),
    )
}

fn read_fence(lines: &[&str], from: usize, lang: String) -> (Block, usize) {
    let mut at = from + 1;
    while at < lines.len() && lines[at].trim() != "```" {
        at += 1;
    }
    let block = Block::Code {
        text: lines[from + 1..at].join("\n"),
        lang,
        unclosed: at >= lines.len(),
    };
    (block, at + 1)
}

fn indented(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches(' ');
    (line.len() - rest.len() <= 3).then_some(rest)
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let rest = indented(line)?;
    let level = rest.len() - rest.trim_start_matches('#').len();
    let after = rest.get(level..)?;
    if !(1..=6).contains(&level) || !after.starts_with(char::is_whitespace) {
        return None;
    }
    let text = after.trim().trim_end_matches('#').trim_end();
    Some((u8::try_from(level).unwrap_or(6), text))
}

fn is_rule(line: &str) -> bool {
    let Some(rest) = indented(line) else {
        return false;
    };
    let Some(mark) = rest.chars().next().filter(|c| "-*_".contains(*c)) else {
        return false;
    };
    rest.chars().all(|c| c == mark || c.is_whitespace())
        && rest.chars().filter(|c| *c == mark).count() >= 3
}

fn quoted(line: &str) -> Option<&str> {
    let rest = indented(line)?.strip_prefix('>')?;
    Some(rest.strip_prefix(char::is_whitespace).unwrap_or(rest))
}

struct Entry {
    indent: usize,
    ordered: bool,
    number: u32,
    text: String,
}

fn entry(line: &str) -> Option<Entry> {
    let line = line.replace('\t', TAB);
    let rest = line.trim_start();
    let indent = line.len() - rest.len();
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (ordered, after) = if (1..=9).contains(&digits) {
        (true, rest[digits..].strip_prefix(['.', ')'])?)
    } else {
        (false, rest.strip_prefix(['-', '*', '+'])?)
    };
    if !after.starts_with(char::is_whitespace) {
        return None;
    }
    Some(Entry {
        indent,
        ordered,
        number: rest[..digits].parse().unwrap_or(0),
        text: after.trim_start().to_string(),
    })
}

/// Items, their wrapped continuation lines, and blank lines that sit between items.
fn read_list(lines: &[&str], from: usize) -> (Vec<Entry>, usize) {
    let mut entries: Vec<Entry> = Vec::new();
    let mut at = from;
    while at < lines.len() {
        let line = lines[at];
        if let Some(found) = entry(line) {
            entries.push(found);
        } else if line.trim().is_empty() {
            if lines.get(at + 1).and_then(|next| entry(next)).is_none() {
                break;
            }
        } else if line.starts_with(char::is_whitespace)
            && fence(line).is_none()
            && quoted(line).is_none()
        {
            let Some(last) = entries.last_mut() else {
                break;
            };
            last.text.push('\n');
            last.text.push_str(line.trim());
        } else {
            break;
        }
        at += 1;
    }
    (entries, at)
}

fn lists(entries: &[Entry]) -> Vec<Block> {
    let mut at = 0;
    let mut out = Vec::new();
    while at < entries.len() {
        out.push(Block::List(build(entries, &mut at, 0)));
    }
    out
}

/// One list from the entries in order, with deeper-indented entries under the item above them.
fn build(entries: &[Entry], at: &mut usize, depth: usize) -> List {
    let first = &entries[*at];
    let mut items: Vec<ListItem> = Vec::new();
    while let Some(next) = entries.get(*at) {
        if next.indent < first.indent {
            break;
        }
        if next.indent > first.indent && depth < QUOTE_DEPTH_MAX {
            if let Some(last) = items.last_mut() {
                last.children.push(build(entries, at, depth + 1));
                continue;
            }
        }
        if next.ordered != first.ordered {
            break;
        }
        items.push(ListItem {
            inline: parse_inline(&next.text),
            children: Vec::new(),
        });
        *at += 1;
    }
    List {
        ordered: first.ordered,
        start: first.number,
        items,
    }
}
