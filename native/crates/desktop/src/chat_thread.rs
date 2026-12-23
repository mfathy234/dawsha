//! How the thread is laid out: day breaks, folded runs of reads and searches, how long each turn took, folded long
//! messages and the words find can match. Pure, so nothing here draws or touches the window.

use chrono::{DateTime, Datelike, Local, TimeZone};
use dawsha_chat::markdown::{Block, Inline, List};
use dawsha_chat::{ToolCall, ToolCard, Turn};
use std::collections::HashMap;

/// A run of quiet tools shorter than this stays as plain rows.
const GROUP_MIN: usize = 3;
/// A message longer than this many lines shows only its start until it is opened.
pub const FOLD_LINES: usize = 14;

/// One thing the thread draws; `rows` are indexes into the turns given to [`entries`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Day(i64),
    Group {
        key: String,
        rows: Vec<usize>,
        label: String,
    },
    Row(usize),
}

pub fn fold_key(session: u64, row: usize) -> String {
    format!("m:{session}:{row}")
}

/// A finished read or search with nothing to show: no failure, no picture, no card.
fn quiet(turn: &Turn) -> bool {
    turn.image_data.is_empty()
        && turn.image_errors.is_empty()
        && turn.tool.as_ref().is_some_and(|call| {
            matches!(call.verb.as_str(), "Read" | "Searched")
                && call.done
                && !call.failed
                && call.card.is_none()
        })
}

fn day_of(at: i64) -> Option<(i32, u32)> {
    let date: DateTime<Local> = Local.timestamp_millis_opt(at).single()?;
    Some((date.year(), date.ordinal()))
}

/// The rows as thread entries: a break before each new day, and runs of three or more quiet tools folded into one.
pub fn entries(turns: &[Option<&Turn>]) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut run: Vec<usize> = Vec::new();
    let mut day = None;
    for (index, turn) in turns.iter().enumerate() {
        let at = turn.and_then(|turn| turn.at);
        let new_day = at.and_then(day_of).filter(|found| day != Some(*found));
        if let (Some(found), Some(at)) = (new_day, at) {
            flush(&mut out, &mut run, turns, Some(index));
            day = Some(found);
            out.push(Entry::Day(at));
        }
        if turn.is_some_and(quiet) {
            run.push(index);
            continue;
        }
        flush(&mut out, &mut run, turns, Some(index));
        out.push(Entry::Row(index));
    }
    flush(&mut out, &mut run, turns, None);
    out
}

fn flush(out: &mut Vec<Entry>, run: &mut Vec<usize>, turns: &[Option<&Turn>], next: Option<usize>) {
    let rows = std::mem::take(run);
    if rows.len() < GROUP_MIN {
        out.extend(rows.into_iter().map(Entry::Row));
        return;
    }
    let turn = |index: usize| turns.get(index).copied().flatten();
    let call = |index: usize| turn(index).and_then(|turn| turn.tool.as_ref());
    let reads = count(&rows, &call, "Read");
    let searches = count(&rows, &call, "Searched");
    let start = turn(rows[0]).and_then(|turn| turn.at);
    let end = next
        .and_then(turn)
        .and_then(|turn| turn.at)
        .or_else(|| rows.last().and_then(|last| turn(*last)?.at));
    let ms = start.zip(end).map(|(start, end)| end - start);
    let key =
        call(rows[0]).map_or_else(|| format!("g:{}", rows[0]), |call| format!("g:{}", call.id));
    out.push(Entry::Group {
        key,
        label: group_label(reads, searches, ms.filter(|ms| *ms >= 1000)),
        rows,
    });
}

fn count<'a>(
    rows: &[usize],
    call: &impl Fn(usize) -> Option<&'a Box<ToolCall>>,
    verb: &str,
) -> usize {
    rows.iter()
        .filter(|row| call(**row).is_some_and(|call| call.verb == verb))
        .count()
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// "Read 14 files, searched 6 times · 22s".
pub fn group_label(reads: usize, searches: usize, ms: Option<i64>) -> String {
    let mut parts = Vec::new();
    if reads > 0 {
        parts.push(format!("Read {}", plural(reads, "file", "files")));
    }
    if searches > 0 {
        let word = if reads > 0 { "searched" } else { "Searched" };
        parts.push(format!("{word} {}", plural(searches, "time", "times")));
    }
    let label = parts.join(", ");
    match ms {
        Some(ms) => format!("{label} · {}", duration(ms)),
        None => label,
    }
}

/// "22s", "2m 14s", "1h 5m": the two largest units, no zero parts.
pub fn duration(ms: i64) -> String {
    let total = ((ms + 500) / 1000).max(1);
    let (hours, minutes, seconds) = (total / 3600, total % 3600 / 60, total % 60);
    let pair = |big: i64, big_unit: &str, small: i64, small_unit: &str| match small {
        0 => format!("{big}{big_unit}"),
        _ => format!("{big}{big_unit} {small}{small_unit}"),
    };
    if hours > 0 {
        pair(hours, "h", minutes, "m")
    } else if minutes > 0 {
        pair(minutes, "m", seconds, "s")
    } else {
        format!("{seconds}s")
    }
}

/// How long each answered turn took, keyed by the row of its last reply. A turn still running is left out.
pub fn worked(turns: &[Option<&Turn>], working: bool) -> HashMap<usize, String> {
    let users: Vec<usize> = (0..turns.len())
        .filter(|index| turns[*index].is_some_and(|turn| turn.role == "user"))
        .collect();
    let mut out = HashMap::new();
    for (place, start) in users.iter().enumerate() {
        let end = users.get(place + 1).copied().unwrap_or(turns.len());
        if working && end == turns.len() {
            continue;
        }
        let slice = &turns[*start..end];
        let asked = slice[0].and_then(|turn| turn.at);
        let reply = slice
            .iter()
            .rposition(|turn| turn.is_some_and(|turn| turn.role == "assistant"));
        let last = slice.iter().rev().find_map(|turn| turn.and_then(|t| t.at));
        let (Some(asked), Some(reply), Some(last)) = (asked, reply, last) else {
            continue;
        };
        if last - asked < 1000 {
            continue;
        }
        let tools = slice
            .iter()
            .filter(|turn| turn.is_some_and(|turn| turn.role == "tool"))
            .count();
        let mut label = format!("Worked {}", duration(last - asked));
        if tools > 0 {
            label = format!("{label} · {}", plural(tools, "tool", "tools"));
        }
        out.insert(start + reply, label);
    }
    out
}

/// "Today", "Yesterday", or the date.
pub fn day_label(at: i64, now: i64) -> String {
    let Some(date) = Local.timestamp_millis_opt(at).single() else {
        return String::new();
    };
    if day_of(at) == day_of(now) {
        return "Today".into();
    }
    if day_of(at) == day_of(now - 24 * 60 * 60 * 1000) {
        return "Yesterday".into();
    }
    let same_year = day_of(at).map(|day| day.0) == day_of(now).map(|day| day.0);
    let format = if same_year {
        "%a, %-d %b"
    } else {
        "%a, %-d %b %Y"
    };
    date.format(format).to_string()
}

pub fn time_label(at: i64) -> Option<String> {
    let date = Local.timestamp_millis_opt(at).single()?;
    Some(date.format("%H:%M").to_string())
}

const FOLD_MIN_HIDDEN: usize = 8;
const ONE_BLOCK_MAX: usize = 40;

/// The start of a long message and how many lines it hides.
pub fn fold(text: &str) -> (&str, usize) {
    let lines: Vec<&str> = text.split('\n').collect();
    if lines.len() <= FOLD_LINES {
        return (text, 0);
    }
    let keep = match split_block(&lines) {
        Some((start, _)) if lines[..start].iter().any(|line| !line.trim().is_empty()) => start,
        Some((_, end)) => end,
        None => FOLD_LINES,
    };
    if keep + FOLD_MIN_HIDDEN > lines.len() {
        return (text, 0);
    }
    let rest = lines[keep..].join("\n");
    if lines.len() - keep <= ONE_BLOCK_MAX && dawsha_chat::markdown::parse(&rest).len() < 2 {
        return (text, 0);
    }
    let cut = lines[..keep]
        .iter()
        .map(|line| line.len() + 1)
        .sum::<usize>()
        - 1;
    (&text[..cut], lines.len() - keep)
}

/// The table or diagram the fold would cut in two, as its first line and the line after its last.
fn split_block(lines: &[&str]) -> Option<(usize, usize)> {
    let row = |line: &&str| line.trim_start().starts_with('|');
    let mut fence: Option<(usize, bool)> = None;
    for (index, line) in lines.iter().enumerate().take(FOLD_LINES) {
        if let Some(word) = line.trim_start().strip_prefix("```") {
            fence = match fence {
                Some(_) => None,
                None => Some((index, word.trim() == "mermaid")),
            };
        }
    }
    if let Some((start, diagram)) = fence {
        let close = lines[FOLD_LINES..]
            .iter()
            .position(|line| line.trim_start().starts_with("```"));
        let end = close.map_or(lines.len(), |at| FOLD_LINES + at + 1);
        return diagram.then_some((start, end));
    }
    if !(row(&lines[FOLD_LINES - 1]) && row(&lines[FOLD_LINES])) {
        return None;
    }
    let before = lines[..FOLD_LINES]
        .iter()
        .rev()
        .take_while(|line| row(line));
    let after = lines[FOLD_LINES..].iter().take_while(|line| row(line));
    Some((FOLD_LINES - before.count(), FOLD_LINES + after.count()))
}

/// What an opened call prints: the command and its output.
pub fn printed(call: &ToolCall) -> String {
    let output = if call.output.is_empty() {
        "No output."
    } else {
        &call.output
    };
    if call.verb == "Ran" && !call.id.starts_with("cmd:") {
        format!("$ {}\n\n{output}", call.target)
    } else {
        output.to_string()
    }
}

/// The text of every run the thread draws for these blocks, in the order it draws them.
pub fn runs<'a>(blocks: &'a [Block], out: &mut Vec<&'a str>) {
    for block in blocks {
        match block {
            Block::Paragraph(inline) | Block::Heading { inline, .. } => inline_runs(inline, out),
            Block::Code { text, .. } => out.push(text),
            Block::Quote(inner) => runs(inner, out),
            Block::Rule => {}
            Block::List(list) => list_runs(list, out),
            Block::Table(table) => {
                for cell in table.head.iter().chain(table.rows.iter().flatten()) {
                    inline_runs(cell, out);
                }
            }
        }
    }
}

fn list_runs<'a>(list: &'a List, out: &mut Vec<&'a str>) {
    for item in &list.items {
        inline_runs(&item.inline, out);
        for child in &item.children {
            list_runs(child, out);
        }
    }
}

fn inline_runs<'a>(inline: &'a [Inline], out: &mut Vec<&'a str>) {
    for part in inline {
        match part {
            Inline::Text(text) | Inline::Code(text) | Inline::Link { text, .. } => out.push(text),
            Inline::Bold(children) | Inline::Italic(children) => inline_runs(children, out),
        }
    }
}

/// Where each occurrence of `query` starts and ends in `text`, ignoring case, without overlaps.
pub fn matches(text: &str, query: &str) -> Vec<(usize, usize)> {
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let mut found = Vec::new();
    if needle.is_empty() {
        return found;
    }
    let mut skip = 0;
    for (start, _) in text.char_indices() {
        if start < skip {
            continue;
        }
        let mut wanted = needle.iter();
        let mut end = start;
        for (at, c) in text[start..].char_indices() {
            let mut lower = c.to_lowercase();
            if !lower.all(|c| wanted.next() == Some(&c)) {
                break;
            }
            if wanted.len() == 0 {
                end = start + at + c.len_utf8();
                break;
            }
        }
        if end > start {
            found.push((start, end));
            skip = end;
        }
    }
    found
}

/// What a tool row hides until it is opened, searched so that find can open it.
pub fn hidden_text(call: &ToolCall) -> String {
    let card = match &call.card {
        Some(ToolCard::Plan(plan)) => plan.as_str(),
        _ => "",
    };
    let Some(diff) = &call.diff else {
        return format!("{}\n{card}", call.output);
    };
    let lines = diff.lines.iter().map(|line| line.text.as_str());
    lines.collect::<Vec<_>>().join("\n")
}
