//! The short block a note holds for a drawing. It stays readable text, and its words are what search
//! and agents read. Every value is on a line that starts with its key, so no name can close the fence.

use super::model::NAME_MAX;
use super::store::valid_id;
use std::ops::Range;

const OPEN: &str = "```drawing";
const CLOSE: &str = "```";
const WORDS_TOTAL: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub id: String,
    pub name: String,
    pub words: Vec<String>,
}

/// A block and the bytes of the body it takes, without the line end after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub span: Range<usize>,
    pub block: Block,
}

/// `text` as one line without control characters.
pub fn one_line(text: &str, max: usize) -> String {
    let line: String = text
        .chars()
        .map(|c| match c {
            '\u{2028}' | '\u{2029}' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    line.trim().chars().take(max).collect()
}

pub fn render(block: &Block) -> String {
    let mut text = format!(
        "{OPEN}\nid: {}\nname: {}\n",
        block.id,
        one_line(&block.name, NAME_MAX)
    );
    let mut left = WORDS_TOTAL;
    for words in &block.words {
        let line = one_line(words, left);
        if line.is_empty() {
            continue;
        }
        left -= line.chars().count();
        text.push_str(&format!("words: {line}\n"));
    }
    text.push_str(CLOSE);
    text
}

fn fence(line: &str) -> Option<(char, usize, &str)> {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return None;
    }
    let sign = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = rest.chars().take_while(|c| *c == sign).count();
    (length >= 3).then(|| (sign, length, rest[length..].trim()))
}

fn read(inside: &[&str]) -> Option<Block> {
    let value = |line: &str, key: &str| line.strip_prefix(key).map(|v| v.trim().to_string());
    let id = inside.iter().find_map(|l| value(l, "id:"))?;
    valid_id(&id).then(|| Block {
        name: inside
            .iter()
            .find_map(|l| value(l, "name:"))
            .unwrap_or_default(),
        words: inside.iter().filter_map(|l| value(l, "words:")).collect(),
        id,
    })
}

/// The drawing blocks of a body, in order. One inside another fence is that fence's text.
pub fn find(body: &str) -> Vec<Found> {
    let lines: Vec<&str> = body.split_inclusive('\n').collect();
    let bare: Vec<&str> = lines
        .iter()
        .map(|l| l.trim_end_matches(['\n', '\r']))
        .collect();
    let mut found = Vec::new();
    let (mut at, mut offset) = (0, 0);
    while at < lines.len() {
        let end = fence(bare[at]).and_then(|(sign, length, _)| {
            bare[at + 1..].iter().position(|l| {
                fence(l).is_some_and(|(s, n, info)| s == sign && n >= length && info.is_empty())
            })
        });
        let Some(end) = end.map(|end| at + 1 + end) else {
            offset += lines[at].len();
            at += 1;
            continue;
        };
        let start = offset;
        offset += lines[at..=end].iter().map(|l| l.len()).sum::<usize>();
        if bare[at].trim() == OPEN {
            if let Some(block) = read(&bare[at + 1..end]) {
                let tail = lines[end].len() - bare[end].len();
                found.push(Found {
                    span: start..offset - tail,
                    block,
                });
            }
        }
        at = end + 1;
    }
    found
}

/// The body with `block` in place of the first block with the id `old`, or at its end.
pub fn put(body: &str, old: &str, block: &Block) -> String {
    let text = render(block);
    match find(body).into_iter().find(|f| f.block.id == old) {
        Some(found) => format!(
            "{}{text}{}",
            &body[..found.span.start],
            &body[found.span.end..]
        ),
        None if body.is_empty() || body.ends_with('\n') => format!("{body}{text}"),
        None => format!("{body}\n{text}"),
    }
}
