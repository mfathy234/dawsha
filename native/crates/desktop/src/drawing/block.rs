//! The short block a note holds for a drawing. It stays readable text, and its words are what search
//! and agents read. Every value is on a line that starts with its key, so no name can close the fence.

use super::model::NAME_MAX;
use super::store::valid_id;
use crate::note_blocks;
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

/// What the lines between the fences of a drawing block name; none without a sound id.
pub fn read(inside: &[&str]) -> Option<Block> {
    let value = |line: &str, key: &str| {
        let line = line.trim_end_matches(['\n', '\r']);
        line.strip_prefix(key).map(|v| v.trim().to_string())
    };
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
    let mut at = 0;
    let mut found = Vec::new();
    for part in note_blocks::split(body) {
        let raw = part.raw();
        if let note_blocks::Block::Drawing(sketch) = part {
            found.push(Found {
                span: at..at + raw.trim_end_matches(['\n', '\r']).len(),
                block: sketch.named,
            });
        }
        at += raw.len();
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
        None => {
            let (before, after) = body.split_at(note_blocks::end_for_block(body));
            let gap = match before.is_empty() || before.ends_with('\n') {
                true => "",
                false => "\n",
            };
            let end = if after.is_empty() { "" } else { "\n" };
            format!("{before}{gap}{text}{end}{after}")
        }
    }
}
