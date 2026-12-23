//! The prompt being typed, read off the screen by the released app's rules: the agent's input box, or its open
//! composer line. What was typed is never taken from the keys.

use regex::Regex;
use std::sync::LazyLock;

static RULE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\s*[─━═]{4,}\s*$").ok());
static MARKER: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(?:[>❯›]|[!*]|▌)(?:\s+|$)").ok());

fn is(rule: &LazyLock<Option<Regex>>, text: &str) -> bool {
    rule.as_ref().is_some_and(|rule| rule.is_match(text))
}

fn unmarked(text: &str) -> String {
    MARKER
        .as_ref()
        .map_or_else(|| text.to_owned(), |m| m.replace(text, "").into_owned())
}

/// A row and the columns it had left.
struct Row {
    text: String,
    room: isize,
}

fn assemble(rows: &[Row]) -> Option<String> {
    let mut out = String::new();
    for (index, row) in rows.iter().enumerate() {
        if let Some(previous) = index.checked_sub(1).map(|i| &rows[i]) {
            let word = row.text.split_whitespace().next().unwrap_or_default();
            if previous.room > 0 {
                let wrapped = !word.is_empty() && word.chars().count() as isize + 1 > previous.room;
                out.push(if wrapped { ' ' } else { '\n' });
            }
        }
        out.push_str(&row.text);
    }
    let out = out.trim_end().to_owned();
    (!out.is_empty()).then_some(out)
}

fn inside(line: &str) -> Option<&str> {
    let edge = ['│', '┃'];
    line.trim_start()
        .strip_prefix(edge)?
        .trim_end()
        .strip_suffix(edge)
}

fn boxed(lines: &[String]) -> Option<String> {
    let mut end = lines.len();
    while end > 0 {
        if inside(&lines[end - 1]).is_none() {
            end -= 1;
            continue;
        }
        let mut start = end - 1;
        while start > 0 && inside(&lines[start - 1]).is_some() {
            start -= 1;
        }
        if is(&MARKER, inside(&lines[start]).unwrap_or_default().trim()) {
            let rows: Vec<Row> = lines[start..end]
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    let inner = inside(line).unwrap_or_default();
                    let kept = inner.trim_end_matches(' ');
                    let room = inner.chars().count() as isize - kept.chars().count() as isize - 1;
                    let kept = kept.strip_prefix(' ').unwrap_or(kept);
                    let text = if i == 0 {
                        unmarked(kept)
                    } else {
                        indented(kept).to_owned()
                    };
                    Row { text, room }
                })
                .collect();
            return assemble(&rows);
        }
        end = start;
    }
    None
}

fn indented(line: &str) -> &str {
    let line = line.strip_prefix(' ').unwrap_or(line);
    line.strip_prefix(' ').unwrap_or(line)
}

fn open_composer(lines: &[String], cols: usize) -> Option<String> {
    for index in (0..lines.len()).rev() {
        let text = lines[index].trim_end();
        let ruled = index > 0 && is(&RULE, &lines[index - 1]);
        if !is(&MARKER, text) || !(ruled || text.starts_with('›') || text.starts_with('▌')) {
            continue;
        }
        let mut rows = Vec::new();
        for (next, raw) in lines.iter().enumerate().skip(index) {
            let raw = raw.trim_end();
            if next > index && (raw.is_empty() || is(&RULE, raw) || !raw.starts_with("  ")) {
                break;
            }
            let room = cols as isize - raw.chars().count() as isize;
            let text = if next == index {
                unmarked(raw)
            } else {
                indented(raw).to_owned()
            };
            rows.push(Row { text, room });
        }
        return assemble(&rows);
    }
    None
}

pub fn extract(lines: &[String], cols: usize) -> Option<String> {
    boxed(lines).or_else(|| open_composer(lines, cols))
}
