//! The inline syntax chat understands: `code`, **bold**, *italic* and [text](url). Anything else stays plain text.

/// How far ahead a closing mark is looked for, so a stray `*` cannot cost a scan of a whole long message.
const SPAN_MAX: usize = 2_000;
const DEPTH_MAX: usize = 4;
const ESCAPABLE: &str = "\\`*[]()|#>_-+.!~";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Code(String),
    Bold(Vec<Inline>),
    Italic(Vec<Inline>),
    Link { text: String, url: String },
}

/// Only web links can be opened; anything else is shown as its text.
pub fn is_web_link(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"));
    rest.is_some_and(|rest| !rest.is_empty()) && !url.contains(char::is_whitespace)
}

pub fn parse_inline(text: &str) -> Vec<Inline> {
    let chars: Vec<char> = text.chars().collect();
    spans(&chars, 0)
}

fn spans(chars: &[char], depth: usize) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut at = 0;
    while at < chars.len() {
        if chars[at] == '\\' && chars.get(at + 1).is_some_and(|c| ESCAPABLE.contains(*c)) {
            plain.push(chars[at + 1]);
            at += 2;
            continue;
        }
        let found = (depth < DEPTH_MAX)
            .then(|| match_at(chars, at, depth))
            .flatten();
        let Some((node, end)) = found else {
            plain.push(chars[at]);
            at += 1;
            continue;
        };
        if !plain.is_empty() {
            out.push(Inline::Text(std::mem::take(&mut plain)));
        }
        out.push(node);
        at = end;
    }
    if !plain.is_empty() {
        out.push(Inline::Text(plain));
    }
    out
}

fn match_at(chars: &[char], at: usize, depth: usize) -> Option<(Inline, usize)> {
    match chars[at] {
        '`' => code_at(chars, at),
        '*' => bold_at(chars, at, depth).or_else(|| italic_at(chars, at, depth)),
        '[' => link_at(chars, at),
        _ => None,
    }
}

fn find(chars: &[char], from: usize, wanted: char) -> Option<usize> {
    let end = chars.len().min(from.saturating_add(SPAN_MAX));
    (from..end).find(|at| chars[*at] == wanted)
}

fn code_at(chars: &[char], at: usize) -> Option<(Inline, usize)> {
    let close = find(chars, at + 1, '`').filter(|close| *close > at + 1)?;
    let text: String = chars[at + 1..close].iter().collect();
    (!text.contains('\n')).then(|| (Inline::Code(text), close + 1))
}

fn space_at(chars: &[char], at: usize) -> bool {
    chars.get(at).is_none_or(|c| c.is_whitespace())
}

fn bold_at(chars: &[char], at: usize, depth: usize) -> Option<(Inline, usize)> {
    if chars.get(at + 1) != Some(&'*') || space_at(chars, at + 2) {
        return None;
    }
    let end = chars.len().min(at.saturating_add(SPAN_MAX));
    let close = (at + 3..end).find(|close| {
        chars[*close] == '*' && chars.get(close + 1) == Some(&'*') && !space_at(chars, close - 1)
    })?;
    let inner = spans(&chars[at + 2..close], depth + 1);
    Some((Inline::Bold(inner), close + 2))
}

fn italic_at(chars: &[char], at: usize, depth: usize) -> Option<(Inline, usize)> {
    if chars.get(at + 1) == Some(&'*') || space_at(chars, at + 1) {
        return None;
    }
    let end = chars.len().min(at.saturating_add(SPAN_MAX));
    let close = (at + 2..end).find(|close| {
        chars[*close] == '*'
            && chars[close - 1] != '\\'
            && chars.get(close + 1) != Some(&'*')
            && !space_at(chars, close - 1)
    })?;
    let inner = spans(&chars[at + 1..close], depth + 1);
    Some((Inline::Italic(inner), close + 1))
}

fn link_at(chars: &[char], at: usize) -> Option<(Inline, usize)> {
    let mid = find(chars, at + 1, ']')?;
    if chars.get(mid + 1) != Some(&'(') {
        return None;
    }
    let label: String = chars[at + 1..mid].iter().collect();
    let close = find(chars, mid + 2, ')')?;
    let url: String = chars[mid + 2..close].iter().collect();
    let url = url.trim().to_string();
    let bad_label = label.is_empty() || label.contains(['\n', '[']);
    if bad_label || url.is_empty() || url.contains(char::is_whitespace) {
        return None;
    }
    Some((Inline::Link { text: label, url }, close + 1))
}
