//! A note's body as blocks: words, fenced mermaid drawn as pictures and the reference to a drawing kept in its own
//! file. Joining them gives the body back. Pure.

use crate::drawing::block::{self as drawing, Block as Drawn};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Text(String),
    Diagram(Fence),
    Drawing(Sketch),
}

/// A drawing's block: what it names, and its lines as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sketch {
    pub raw: String,
    pub named: Drawn,
}

/// A closed mermaid fence: its opening line, what it holds and its closing line, each as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence {
    pub open: String,
    pub source: String,
    pub close: String,
}

impl Fence {
    pub fn new(source: &str) -> Self {
        let source = source.trim_end();
        let mark = "`".repeat(mark_for(source));
        Self {
            open: format!("{mark}mermaid\n"),
            source: format!("{source}\n"),
            close: format!("{mark}\n"),
        }
    }

    /// The diagram's text, without its last line end.
    pub fn text(&self) -> &str {
        self.source.trim_end()
    }
}

/// Longer than any run of backticks that starts a line of `source`, so none of them closes the fence.
fn mark_for(source: &str) -> usize {
    source
        .lines()
        .map(|line| line.trim_start().chars().take_while(|c| *c == '`').count())
        .max()
        .map_or(3, |run| (run + 1).max(3))
}

impl Block {
    pub fn raw(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Diagram(fence) => [&*fence.open, &fence.source, &fence.close].concat(),
            Self::Drawing(sketch) => sketch.raw.clone(),
        }
    }
}

struct Mark<'a> {
    sign: char,
    length: usize,
    info: &'a str,
}

fn mark(line: &str) -> Option<Mark<'_>> {
    let line = line.trim_end_matches(['\n', '\r']);
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return None;
    }
    let sign = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = rest.chars().take_while(|c| *c == sign).count();
    let info = rest[length..].trim();
    (length >= 3 && !(sign == '`' && info.contains('`'))).then_some(Mark { sign, length, info })
}

fn closes(line: &str, open: &Mark<'_>) -> bool {
    mark(line).is_some_and(|m| m.sign == open.sign && m.length >= open.length && m.info.is_empty())
}

/// The blocks of a body: words stand before, between and after every other block, empty when there are none.
/// An unclosed fence stays words.
pub fn split(body: &str) -> Vec<Block> {
    let lines: Vec<&str> = body.split_inclusive('\n').collect();
    let mut blocks = Vec::new();
    let mut words = String::new();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        let found = mark(line).and_then(|open| {
            let end = lines[at + 1..].iter().position(|l| closes(l, &open))?;
            Some((open, at + 1 + end))
        });
        let Some((open, end)) = found else {
            words.push_str(line);
            at += 1;
            continue;
        };
        let sketch = (open.sign == '`' && open.info == "drawing")
            .then(|| drawing::read(&lines[at + 1..end]))
            .flatten();
        if let Some(named) = sketch {
            blocks.push(Block::Text(std::mem::take(&mut words)));
            blocks.push(Block::Drawing(Sketch {
                raw: lines[at..=end].concat(),
                named,
            }));
        } else if open.info.eq_ignore_ascii_case("mermaid") {
            blocks.push(Block::Text(std::mem::take(&mut words)));
            blocks.push(Block::Diagram(Fence {
                open: line.to_string(),
                source: lines[at + 1..end].concat(),
                close: lines[end].to_string(),
            }));
        } else {
            words.push_str(&lines[at..=end].concat());
        }
        at = end + 1;
    }
    blocks.push(Block::Text(words));
    blocks
}

/// The body again. A block that was changed never runs into its neighbour's line.
pub fn join(blocks: &[Block]) -> String {
    let mut body = String::new();
    let mut after_fence = false;
    for block in blocks {
        let raw = block.raw();
        if raw.is_empty() {
            continue;
        }
        let fence = !matches!(block, Block::Text(_));
        if (fence || after_fence) && !body.is_empty() && !body.ends_with('\n') {
            body.push('\n');
        }
        body.push_str(&raw);
        after_fence = fence;
    }
    body
}

fn followed(blocks: &[Block], at: usize) -> bool {
    at + 1 < blocks.len()
}

/// What the editor of the words at `at` shows: without the line end that only separates them from what follows.
pub fn shown(blocks: &[Block], at: usize) -> &str {
    let Some(Block::Text(text)) = blocks.get(at) else {
        return "";
    };
    if !followed(blocks, at) {
        return text;
    }
    let cut = text.strip_suffix('\n').unwrap_or(text);
    cut.strip_suffix('\r').unwrap_or(cut)
}

/// The blocks after the editor of the words at `at` came to hold `typed`.
pub fn typed(blocks: &[Block], at: usize, typed: &str) -> Vec<Block> {
    let mut next = blocks.to_vec();
    let Some(Block::Text(old)) = blocks.get(at) else {
        return next;
    };
    let text = if followed(blocks, at) && !typed.is_empty() {
        let end = if old.ends_with("\r\n") { "\r\n" } else { "\n" };
        format!("{typed}{end}")
    } else if followed(blocks, at) {
        String::new()
    } else {
        typed.trim_end_matches('\n').to_string()
    };
    next[at] = Block::Text(text);
    next
}

fn may_hold_fence(body: &str) -> bool {
    body.contains("```") || body.contains("~~~")
}

/// The diagrams of a body, in order.
pub fn diagrams(body: &str) -> Vec<String> {
    if !may_hold_fence(body) {
        return Vec::new();
    }
    split(body)
        .iter()
        .filter_map(|block| match block {
            Block::Diagram(fence) => Some(fence.text().to_string()),
            Block::Text(_) | Block::Drawing(_) => None,
        })
        .collect()
}

/// The drawings of a body, in order.
pub fn drawings(body: &str) -> Vec<Drawn> {
    if !may_hold_fence(body) {
        return Vec::new();
    }
    split(body)
        .into_iter()
        .filter_map(|block| match block {
            Block::Drawing(sketch) => Some(sketch.named),
            Block::Text(_) | Block::Diagram(_) => None,
        })
        .collect()
}

/// The body without the first block of the drawing `id`.
pub fn remove_drawing(body: &str, id: &str) -> String {
    let mut blocks = split(body);
    let held = |b: &Block| matches!(b, Block::Drawing(sketch) if sketch.named.id == id);
    if let Some(at) = blocks.iter().position(held) {
        blocks.remove(at);
    }
    join(&blocks)
}

/// The words of a body, for previews.
pub fn words(body: &str) -> String {
    if !may_hold_fence(body) {
        return body.to_string();
    }
    split(body)
        .iter()
        .filter_map(|block| match block {
            Block::Text(text) => Some(text.as_str()),
            Block::Diagram(_) | Block::Drawing(_) => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

/// Where a new block goes: the end, or before a fence nobody closed, which would swallow it.
pub fn end_for_block(body: &str) -> usize {
    let lines: Vec<&str> = body.split_inclusive('\n').collect();
    let mut at = 0;
    while at < lines.len() {
        let Some(open) = mark(lines[at]) else {
            at += 1;
            continue;
        };
        match lines[at + 1..].iter().position(|l| closes(l, &open)) {
            Some(end) => at += end + 2,
            None => return lines[..at].iter().map(|line| line.len()).sum(),
        }
    }
    body.len()
}

/// The body with a diagram at its end.
pub fn add(body: &str, source: &str) -> String {
    let (before, after) = body.split_at(end_for_block(body));
    let mut blocks = split(before);
    blocks.push(Block::Diagram(Fence::new(source)));
    blocks.push(Block::Text(after.to_string()));
    join(&blocks)
}

/// The line an agent reads where a drawing stands: its name and words, never its id.
fn mention(drawn: &Drawn) -> String {
    let words = match drawn.words.is_empty() {
        true => String::new(),
        false => format!(": {}", drawn.words.join(", ")),
    };
    format!("[Drawing \u{201c}{}\u{201d}{words}]", drawn.name)
}

/// The body as an agent reads it.
pub fn for_agents(body: &str) -> String {
    if drawings(body).is_empty() {
        return body.to_string();
    }
    let blocks: Vec<Block> = split(body)
        .into_iter()
        .map(|block| match block {
            Block::Drawing(sketch) => Block::Text(format!("{}\n", mention(&sketch.named))),
            other => other,
        })
        .collect();
    let mut text = String::new();
    for block in &blocks {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&block.raw());
    }
    text
}

/// `text` without any drawing block.
fn without_drawings(text: &str) -> String {
    let mut text = text.to_string();
    while !drawings(&text).is_empty() {
        let kept: Vec<Block> = split(&text)
            .into_iter()
            .filter(|block| !matches!(block, Block::Drawing(_)))
            .collect();
        text = join(&kept);
    }
    text
}

/// What an agent's `text` makes of the body `old`: the drawings of `old` stay, each where the text still mentions
/// it, else at the end. A drawing the agent wrote itself is left out.
pub fn from_agent(old: &str, text: &str) -> String {
    let kept: Vec<Sketch> = split(old)
        .into_iter()
        .filter_map(|block| match block {
            Block::Drawing(sketch) => Some(sketch),
            Block::Text(_) | Block::Diagram(_) => None,
        })
        .collect();
    let text = without_drawings(text);
    if kept.is_empty() {
        return text;
    }
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let mut last = Vec::new();
    for sketch in &kept {
        let raw = format!("{}\n", sketch.raw.trim_end_matches(['\n', '\r']));
        let line = mention(&sketch.named);
        match lines.iter_mut().find(|held| held.trim() == line) {
            Some(held) => *held = raw,
            None => last.push(raw),
        }
    }
    let placed = lines.concat();
    let (before, after) = placed.split_at(end_for_block(&placed));
    let gap = match last.is_empty() || before.is_empty() || before.ends_with('\n') {
        true => "",
        false => "\n",
    };
    let body = format!("{before}{gap}{}{after}", last.concat());
    if drawings(&body).len() == kept.len() {
        return body;
    }
    // Mentioned inside a fence of the agent's: the drawings go first, where nothing can swallow them.
    let raws = kept
        .iter()
        .map(|sketch| format!("{}\n", sketch.raw.trim_end_matches(['\n', '\r'])));
    format!("{}{text}", raws.collect::<String>())
}

/// Where the diagram number `nth` stands among the blocks.
fn place(blocks: &[Block], nth: usize) -> Option<usize> {
    blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| matches!(block, Block::Diagram(_)))
        .nth(nth)
        .map(|(at, _)| at)
}

/// The body with the diagram `was`, at `nth` or wherever it moved to, holding `source`; None when it is gone.
pub fn replace(body: &str, nth: usize, was: &str, source: &str) -> Option<String> {
    let mut blocks = split(body);
    let holds = |block: &Block| matches!(block, Block::Diagram(fence) if fence.text() == was);
    let at = place(&blocks, nth)
        .filter(|at| holds(&blocks[*at]))
        .or_else(|| blocks.iter().position(holds))?;
    let Block::Diagram(old) = &blocks[at] else {
        return None;
    };
    let new = Fence::new(source);
    let kept = mark_for(source) <= old.open.matches(['`', '~']).count();
    blocks[at] = Block::Diagram(if kept {
        Fence {
            source: new.source,
            ..old.clone()
        }
    } else {
        new
    });
    Some(join(&blocks))
}

/// The body without the diagram number `nth`.
pub fn remove(body: &str, nth: usize) -> String {
    let mut blocks = split(body);
    if let Some(at) = place(&blocks, nth) {
        blocks.remove(at);
    }
    join(&blocks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joining_the_blocks_gives_the_body_back_byte_for_byte() {
        for body in [
            "",
            "plain words",
            "a\r\n```mermaid\r\nflowchart TD\r\n```\r\nb\r\n",
            "```mermaid\nflowchart TD\n```",
            "one\n```mermaid\nunclosed",
            "```rust\n```mermaid\nnot one\n```\n",
            "a\r\n```drawing\r\nid: abcdefghij0123456789\r\nname: x\r\n```\r\nb",
            "```drawing\nid: abcdefghij0123456789\nname: مرحبا ``` x\nwords: till\n```",
            "مرحبا\n~~~mermaid\nsequenceDiagram\n    A->>B: أهلا\n~~~\nنهاية\n\n",
        ] {
            assert_eq!(join(&split(body)), body, "{body:?}");
        }
        assert!(diagrams("one\n```mermaid\nunclosed").is_empty());
        assert_eq!(diagrams("a\r\n```mermaid\r\nx\r\n```\r\n"), ["x"]);
    }

    #[test]
    fn a_diagram_is_added_replaced_and_removed_between_words() {
        let body = add("Words", "flowchart TD\n    A-->B");
        assert_eq!(body, "Words\n```mermaid\nflowchart TD\n    A-->B\n```\n");
        let blocks = split(&body);
        assert_eq!(shown(&blocks, 0), "Words");
        assert_eq!(join(&typed(&blocks, 2, "after\n")), format!("{body}after"));
        let was = "flowchart TD\n    A-->B";
        let next = replace(&body, 0, was, "pie").unwrap();
        assert_eq!(diagrams(&next), ["pie"]);
        assert_eq!(replace(&next, 0, was, "x"), None);
        assert_eq!(remove(&next, 0), "Words\n");
        assert_eq!(diagrams(&add("", "a\n```\nb")), ["a\n```\nb"]);
        assert_eq!(
            add("a\n```\nstray", "pie"),
            "a\n```mermaid\npie\n```\n```\nstray"
        );
    }

    #[test]
    fn an_agent_never_sees_removes_or_writes_a_drawing() {
        let id = "abcdefghij0123456789";
        let block = format!("```drawing\nid: {id}\nname: Till\nwords: shop\n```\n");
        let body = format!("one\n{block}two");
        let read = for_agents(&body);
        assert_eq!(read, "one\n[Drawing \u{201c}Till\u{201d}: shop]\ntwo");
        assert_eq!(from_agent(&body, &read), body);
        assert_eq!(from_agent(&body, "new"), format!("new\n{block}"));
        assert_eq!(from_agent(&body, ""), block);
        let fenced = format!("```\n{read}\n```\n");
        for text in [&*fenced, "a\n```\nstray", &block.replace("abc", "xyz")] {
            let ids: Vec<String> = drawings(&from_agent(&body, text))
                .into_iter()
                .map(|drawn| drawn.id)
                .collect();
            assert_eq!(ids, [id], "{text:?}");
        }
        assert_eq!(from_agent("", &format!("a\n{block}")), "a\n");
    }
}
