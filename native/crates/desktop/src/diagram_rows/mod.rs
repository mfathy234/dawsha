//! The text behind the simple diagram editors: a small part of Mermaid read into rows and written back.
//! Anything the rows cannot hold is refused, so an editor never loses it.

mod flow;
mod sequence;

use std::collections::HashSet;

const MAX_CHARS: usize = 20_000;
const MAX_ROWS: usize = 400;

#[derive(Debug, Clone, PartialEq)]
pub enum Rows {
    Sequence(Sequence),
    Flow(Flow),
}

/// The first line the simple editor cannot show, counted from 1.
#[derive(Debug, Clone, PartialEq)]
pub struct NotSimple {
    pub line: usize,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sequence {
    pub people: Vec<Person>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub actor: bool,
}

/// `from`, `to` and `over` are ids of people.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Message {
        from: String,
        to: String,
        dashed: bool,
        text: String,
    },
    Note {
        over: Vec<String>,
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Flow {
    pub across: bool,
    pub nodes: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: String,
    pub shape: Shape,
    pub text: String,
    pub arrows: Vec<Arrow>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Step,
    Question,
    Round,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arrow {
    pub to: String,
    pub label: String,
}

/// A line's number and its trimmed text.
type Line<'a> = (usize, &'a str);

/// Why a line is refused, before its number is added.
type Refusal = &'static str;

const TOO_MANY: Refusal = "more than 400 people, steps or boxes";

fn not_simple(line: usize, reason: &str) -> NotSimple {
    NotSimple {
        line,
        reason: reason.to_string(),
    }
}

pub fn read(text: &str) -> Result<Rows, NotSimple> {
    if text.chars().nth(MAX_CHARS).is_some() {
        return Err(not_simple(1, "more than 20,000 characters of text"));
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text
        .lines()
        .enumerate()
        .map(|(at, line)| (at + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty());
    let Some((number, header)) = lines.next() else {
        return Err(not_simple(1, "an empty diagram"));
    };
    if header == "sequenceDiagram" {
        return sequence::read(lines).map(Rows::Sequence);
    }
    if header.starts_with("flowchart") || header.starts_with("graph") {
        return flow::read((number, header), lines).map(Rows::Flow);
    }
    Err(not_simple(number, opening_reason(header)))
}

fn opening_reason(line: &str) -> Refusal {
    if line.starts_with("%%{") {
        "a directive"
    } else if line.starts_with("%%") {
        "a comment"
    } else if line.starts_with("---") {
        "a settings block"
    } else {
        "a different kind of diagram"
    }
}

pub fn print(rows: &Rows) -> String {
    match rows {
        Rows::Sequence(rows) => sequence::print(rows),
        Rows::Flow(rows) => flow::print(rows),
    }
}

/// Words Mermaid or the renderer reads as a command.
const RESERVED: &[&str] = &[
    "accdescr",
    "acctitle",
    "activate",
    "actor",
    "alt",
    "and",
    "as",
    "autonumber",
    "box",
    "break",
    "call",
    "class",
    "classdef",
    "click",
    "create",
    "critical",
    "deactivate",
    "default",
    "destroy",
    "details",
    "direction",
    "else",
    "end",
    "flowchart",
    "graph",
    "href",
    "left",
    "link",
    "links",
    "linkstyle",
    "loop",
    "note",
    "o",
    "of",
    "opt",
    "option",
    "over",
    "par",
    "par_over",
    "participant",
    "properties",
    "rect",
    "right",
    "sequencediagram",
    "style",
    "subgraph",
    "title",
    "x",
];

fn reserved(word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    word.starts_with("subgraph") || RESERVED.contains(&word.as_str())
}

/// A safe Mermaid id made from `name`, not one of `taken`.
pub fn new_id(taken: &[&str], name: &str) -> String {
    let taken: HashSet<&str> = taken.iter().copied().collect();
    let words: Vec<&str> = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut base = words.join("_");
    if !base.starts_with(|c: char| c.is_ascii_alphabetic()) {
        base.insert(0, 'n');
    }
    base.truncate(24);
    // A word that starts with "subgraph" stays a command whatever follows it.
    if base.to_ascii_lowercase().starts_with("subgraph") {
        base.insert(0, 'n');
    }
    if !reserved(&base) && !taken.contains(base.as_str()) {
        return base;
    }
    let mut number = 2_usize;
    loop {
        let id = format!("{base}{number}");
        if !taken.contains(id.as_str()) {
            return id;
        }
        number += 1;
    }
}

/// The characters an id is made of.
fn id_end(text: &str) -> usize {
    text.find(|c: char| !c.is_alphanumeric() && c != '_')
        .unwrap_or(text.len())
}

/// Text as a label that Mermaid and the renderer both show as typed, with `#…;` codes where they would not.
fn encode(text: &str) -> String {
    let chars: Vec<char> = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let lead = chars.iter().take_while(|c| c.is_whitespace()).count();
    let tail = chars.iter().rev().take_while(|c| c.is_whitespace()).count();
    let mut out = String::with_capacity(text.len());
    for (at, &c) in chars.iter().enumerate() {
        if at < lead || at + tail >= chars.len() || needs_code(&chars, at) {
            match c {
                '"' => out.push_str("#quot;"),
                _ => out.push_str(&format!("#{};", u32::from(c))),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn needs_code(chars: &[char], at: usize) -> bool {
    let c = chars[at];
    let next = chars.get(at + 1).copied();
    let beside = next == Some(c) || (at > 0 && chars[at - 1] == c);
    match c {
        '#' | ';' | '"' | '<' | '|' => true,
        // `%%` starts a comment and `$$` a formula.
        '%' | '$' => beside,
        // A literal `\n` is a line break.
        '\\' => next == Some('n'),
        '@' => next == Some('{'),
        // Backticks around a label make it Markdown.
        '`' => at == 0 || at + 1 == chars.len(),
        _ => false,
    }
}

/// The typed text of a label, or why the simple editor cannot keep it.
fn decode(label: &str) -> Result<String, Refusal> {
    refuse_markup(label)?;
    let mut out = String::with_capacity(label.len());
    let mut rest = label;
    while let Some(at) = rest.find('#') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        match code(rest)? {
            Some((c, used)) => {
                out.push(if c.is_control() { ' ' } else { c });
                rest = &rest[used..];
            }
            None => out.push('#'),
        }
    }
    out.push_str(rest);
    Ok(out)
}

fn refuse_markup(label: &str) -> Result<(), Refusal> {
    let tag = label
        .split('<')
        .skip(1)
        .any(|after| after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/'));
    let trimmed = label.trim();
    if tag {
        Err("an HTML tag such as a line break")
    } else if label.contains("\\n") {
        Err("a line break inside a label")
    } else if label.contains("$$") {
        Err("a maths formula")
    } else if trimmed.len() > 1 && trimmed.starts_with('`') && trimmed.ends_with('`') {
        Err("Markdown formatting")
    } else {
        Ok(())
    }
}

/// The character of the code that starts after a `#`, with the bytes it takes.
/// None means the `#` is ordinary text.
fn code(after: &str) -> Result<Option<(char, usize)>, Refusal> {
    let end = after
        .bytes()
        .take(11)
        .position(|b| !b.is_ascii_alphanumeric());
    let Some(end) = end.filter(|&end| end > 0 && after.as_bytes()[end] == b';') else {
        return Ok(None);
    };
    let name = &after[..end];
    let number = match name.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => name.parse().ok(),
    };
    let c = number.and_then(char::from_u32).or(match name {
        "quot" => Some('"'),
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        "hearts" => Some('♥'),
        "colon" => Some(':'),
        "semi" => Some(';'),
        _ => None,
    });
    c.map(|c| Some((c, end + 1)))
        .ok_or("a special character code")
}
