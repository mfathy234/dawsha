//! A terminal's history split into blocks: prompts, tool calls and replies, shell commands and permission
//! questions, by the rules of the released app. Terminal output is untrusted: it is only ever shown or copied.

use crate::pane::Kind;
use dawsha_core::message::HistoryRow;
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    Prompt,
    Tool,
    Command,
    Reply,
    Question,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Failed,
    Running,
}

/// One line the program printed: wrapped rows are joined, `rows` says how many screen rows it takes.
#[derive(Debug, Clone)]
pub struct Line {
    pub row: usize,
    pub rows: usize,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub kind: BlockKind,
    pub title: String,
    pub start: usize,
    pub end: usize,
    pub status: Status,
    pub duration: Option<u64>,
    pub diff: bool,
    pub detail: Option<String>,
    /// Row and text of each error line.
    pub errors: Vec<(usize, String)>,
}

const TITLE_MAX: usize = 90;
const ERRORS_KEPT: usize = 4;
const LIVE_ROWS: usize = 14;
const MIN_TIMED_MS: u64 = 1000;

fn regex(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

macro_rules! rules {
    ($($name:ident = $pattern:expr;)*) => {
        $(static $name: LazyLock<Option<Regex>> = LazyLock::new(|| regex($pattern));)*
    };
}

rules! {
    PROMPT = r"^\s{0,2}[>›❯]\s+(\S.*)$";
    OPTION = r"^\d+\.\s";
    SHELL = r"^\s{0,2}\$\s+(\S.*)$";
    SHELL_PROMPT = r"^(?:PS [A-Za-z]:\\[^>]*>|[A-Za-z]:\\[^>]*>|[\w.-]+@[\w.-]+:[^$#]*[$#])\s*(\S.*)$";
    CLAUDE_TOOL = r"^\s{0,2}[●⏺]\s+([A-Za-z_][\w:.-]*)\((.*)$";
    CLAUDE_SUMMARY = r"^\s{0,2}[●⏺]\s+((?:Read|Searched for|Searched|Listed|Fetched|Wrote|Created|Updated|Edited|Ran)\s+\d+.*)$";
    CLAUDE_REPLY = r"^\s{0,2}[●⏺]\s+(\S.*)$";
    CODEX_TOOL = r"^\s{0,2}•\s+(Ran|Edited|Added|Deleted|Explored|Read|Searched|Updated|Called|Applied|Listed|Viewed|Opened|Waited)\b\s*(.*)$";
    CODEX_REPLY = r"^\s{0,2}•\s+(\S.*)$";
    PATCH = r"^\s{0,4}(?:[•●]\s+)?(apply_patch\b.*)$";
    QUESTION = r"^[\s│]*((?:Do you want to|Would you like to)\b.*\?)[\s│]*$";
    DIFF_TITLE = r"^(Update|Edit|MultiEdit|Write|Create|Edited|Added|Deleted|Applied|apply_patch)\b";
    HUNK = r"^\s*@@ ";
    CHANGED = r"^\s*\d*\s*([+-])";
    ERROR = r"✗|✘|\bFAIL(?:ED)?\b|\b[Ee]rror:|\bTraceback \(most recent|\bAssertionError\b|\bExit code [1-9]\d*|\bCommand failed\b|\bpanic:|\b(?:Type|Reference|Syntax)Error\b|^\s*at\s.+:\d+:\d+\)?\s*$";
    COUNT = r"[1-9]\d* (?:failed|failing|errors?)";
    COUNTED = r"\b(\d+) (failed|failing|errors?)\b";
    FRAME = r#"^\s*(?:at\s|File ")"#;
    DURATION = r"(?:\bDuration\s+|\(|·\s*|\bin\s+|\btook\s+)(\d+(?:\.\d+)?)\s*(ms|s|m)\b";
    SEPARATOR = r"^\s*[╭┌]?[─━]{8,}";
    CODEX_INPUT = r"^\s*›\s";
    LOCATION = r"([\w./\\-]+\.\w+):(\d+)(?::\d+)?";
}

fn hit(rule: &LazyLock<Option<Regex>>, text: &str) -> bool {
    rule.as_ref().is_some_and(|rule| rule.is_match(text))
}

fn part<'a>(rule: &LazyLock<Option<Regex>>, text: &'a str, group: usize) -> Option<&'a str> {
    rule.as_ref()?
        .captures(text)?
        .get(group)
        .map(|found| found.as_str())
}

fn clip(text: &str) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() > TITLE_MAX {
        let cut: String = clean.chars().take(TITLE_MAX - 1).collect();
        format!("{cut}…")
    } else {
        clean
    }
}

/// A row's text as the program meant it: rows written in visual order are put back into reading order.
pub fn readable(kind: Kind, text: &str) -> String {
    crate::pane::display_line(text, kind.prints_visual_order())
}

/// The rows of `from..=to` with wrapped rows joined.
pub fn lines(rows: &[HistoryRow], from: usize, to: usize, kind: Kind) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for (row, line) in rows
        .iter()
        .enumerate()
        .skip(from)
        .take((to + 1).saturating_sub(from))
    {
        match out.last_mut() {
            Some(last) if line.wrapped => {
                last.text.push_str(&line.text);
                last.rows += 1;
            }
            _ => out.push(Line {
                row,
                rows: 1,
                text: line.text.clone(),
            }),
        }
    }
    for line in &mut out {
        line.text = readable(kind, &line.text).trim_end().to_string();
    }
    out
}

pub fn text_of(rows: &[HistoryRow], block: &Block, kind: Kind) -> String {
    joined(&lines(rows, block.start, block.end, kind))
}

/// What the block printed after its first line.
pub fn output_of(rows: &[HistoryRow], block: &Block, kind: Kind) -> String {
    let all = lines(rows, block.start, block.end, kind);
    joined(all.get(1..).unwrap_or_default())
}

fn joined(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

struct Start {
    kind: BlockKind,
    title: String,
}

fn start(kind: BlockKind, title: &str) -> Option<Start> {
    Some(Start {
        kind,
        title: clip(title),
    })
}

fn classify(text: &str, shell: bool) -> Option<Start> {
    if shell {
        if let Some(command) = part(&SHELL_PROMPT, text, 1).or_else(|| part(&SHELL, text, 1)) {
            return start(BlockKind::Command, command);
        }
    }
    if let Some(question) = part(&QUESTION, text, 1) {
        return start(BlockKind::Question, question);
    }
    if let Some(prompt) = part(&PROMPT, text, 1).filter(|p| !hit(&OPTION, p)) {
        return start(BlockKind::Prompt, prompt);
    }
    if let Some(name) = part(&CLAUDE_TOOL, text, 1) {
        let arg = part(&CLAUDE_TOOL, text, 2).unwrap_or_default().trim_end();
        let arg = arg.strip_suffix(')').unwrap_or(arg);
        return match name {
            "Bash" => start(BlockKind::Tool, arg),
            _ => start(BlockKind::Tool, &format!("{name} {arg}")),
        };
    }
    if let Some(summary) = part(&CLAUDE_SUMMARY, text, 1) {
        let summary = summary.split("(ctrl+o").next().unwrap_or(summary);
        return start(BlockKind::Tool, summary);
    }
    if let Some(reply) = part(&CLAUDE_REPLY, text, 1) {
        return start(BlockKind::Reply, reply);
    }
    if let Some(verb) = part(&CODEX_TOOL, text, 1) {
        let rest = part(&CODEX_TOOL, text, 2).unwrap_or_default();
        return match verb {
            "Ran" => start(BlockKind::Tool, rest),
            _ => start(BlockKind::Tool, &format!("{verb} {rest}")),
        };
    }
    if let Some(patch) = part(&PATCH, text, 1) {
        return start(BlockKind::Tool, patch);
    }
    part(&CODEX_REPLY, text, 1).and_then(|reply| start(BlockKind::Reply, reply))
}

fn errors_of(body: &[Line]) -> Vec<(usize, String)> {
    let hits = body
        .iter()
        .filter(|l| hit(&ERROR, &l.text) || hit(&COUNT, &l.text));
    let (frames, others): (Vec<_>, Vec<_>) = hits.partition(|l| hit(&FRAME, &l.text));
    let (strong, counts): (Vec<_>, Vec<_>) = others.into_iter().partition(|l| hit(&ERROR, &l.text));
    strong
        .into_iter()
        .chain(counts)
        .chain(frames.into_iter().take(1))
        .take(ERRORS_KEPT)
        .map(|line| {
            let text = line
                .text
                .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '⎿' | '└' | '│'));
            (line.row, clip(text))
        })
        .collect()
}

fn diff_detail(body: &[Line]) -> Option<String> {
    let (mut added, mut removed) = (0, 0);
    for line in body {
        let Some(found) = CHANGED.as_ref().and_then(|r| r.captures(&line.text)) else {
            continue;
        };
        let Some(sign) = found.get(1) else { continue };
        // `+++` and `---` head a file, not a change.
        if line.text[sign.end()..].starts_with("++") || line.text[sign.end()..].starts_with("--") {
            continue;
        }
        if sign.as_str() == "+" {
            added += 1;
        } else {
            removed += 1;
        }
    }
    (added + removed > 0).then(|| format!("+{added} −{removed}"))
}

fn parse_duration(text: &str) -> Option<u64> {
    let found = DURATION.as_ref()?.captures(text)?;
    let number: f64 = found.get(1)?.as_str().parse().ok()?;
    let unit = match found.get(2)?.as_str() {
        "ms" => 1.0,
        "m" => 60_000.0,
        _ => 1000.0,
    };
    Some((number * unit).round() as u64)
}

fn finish(start: Start, mut lines: Vec<Line>, rows: &[HistoryRow]) -> Option<Block> {
    while lines.len() > 1 && lines.last().is_some_and(|l| l.text.trim().is_empty()) {
        lines.pop();
    }
    let first = lines.first()?.row;
    let end = lines.last().map(|l| l.row + l.rows - 1)?;
    let body = match start.kind {
        BlockKind::Prompt | BlockKind::Reply => &[][..],
        _ => lines.get(1..).unwrap_or_default(),
    };
    let errors = errors_of(body);
    let diff = hit(&DIFF_TITLE, &start.title) || body.iter().any(|l| hit(&HUNK, &l.text));
    let timed = matches!(start.kind, BlockKind::Tool | BlockKind::Command);
    let duration = timed
        .then(|| {
            let tail = joined(&lines[lines.len().saturating_sub(4)..]);
            parse_duration(&format!("{}\n{tail}", start.title)).or_else(|| {
                let at = |row: usize| rows.get(row).map(|r| r.at).filter(|at| *at > 0);
                at(end)?
                    .checked_sub(at(first)?)
                    .filter(|ms| *ms >= MIN_TIMED_MS)
            })
        })
        .flatten();
    Some(Block {
        kind: start.kind,
        title: start.title,
        start: first,
        end,
        status: if errors.is_empty() {
            Status::Ok
        } else {
            Status::Failed
        },
        duration,
        diff,
        detail: diff.then(|| diff_detail(body)).flatten(),
        errors,
    })
}

/// The first row of the input box at the bottom, which an agent redraws all the time.
fn live_start(lines: &[Line]) -> usize {
    let tail = &lines[lines.len().saturating_sub(LIVE_ROWS)..];
    tail.iter()
        .find(|l| hit(&SEPARATOR, &l.text))
        .or_else(|| tail.iter().find(|l| hit(&CODEX_INPUT, &l.text)))
        .map_or(usize::MAX, |l| l.row)
}

pub fn parse(rows: &[HistoryRow], kind: Kind, running: bool) -> Vec<Block> {
    let all = lines(rows, 0, rows.len().saturating_sub(1), kind);
    let agent = kind.agent().is_some();
    let limit = if agent { live_start(&all) } else { usize::MAX };
    let mut blocks = Vec::new();
    let mut open: Option<(Start, Vec<Line>)> = None;
    for line in all.into_iter().take_while(|line| line.row < limit) {
        if let Some(next) = classify(&line.text, !agent) {
            if let Some((start, body)) = open.replace((next, Vec::new())) {
                blocks.extend(finish(start, body, rows));
            }
        }
        if let Some((_, body)) = open.as_mut() {
            body.push(line);
        }
    }
    if let Some((start, body)) = open {
        blocks.extend(finish(start, body, rows));
    }
    if running {
        if let Some(last) = blocks.last_mut() {
            last.status = Status::Running;
        }
    }
    blocks
}

pub fn format_duration(ms: u64) -> String {
    let total = ms as f64 / 1000.0;
    if ms < 1000 {
        format!("{ms}ms")
    } else if total < 10.0 {
        format!("{total:.1}s")
    } else if total < 60.0 {
        format!("{}s", total.round())
    } else {
        let minutes = (total / 60.0).floor();
        let rest = (total % 60.0).round();
        if rest == 0.0 {
            format!("{minutes}m")
        } else {
            format!("{minutes}m {rest}s")
        }
    }
}

pub fn count_label(block: &Block) -> String {
    let rows = block.end - block.start + 1;
    format!("{rows} {}", if rows == 1 { "line" } else { "lines" })
}

/// "1 failed" when the output counts failures, otherwise just "failed".
pub fn failure_label(block: &Block) -> String {
    block
        .errors
        .iter()
        .find_map(|(_, text)| {
            let found = COUNTED.as_ref()?.captures(text)?;
            let word = found.get(2)?.as_str();
            let word = if word == "failing" { "failed" } else { word };
            Some(format!("{} {word}", found.get(1)?.as_str()))
        })
        .unwrap_or_else(|| "failed".into())
}

pub fn markdown(block: &Block, text: &str) -> String {
    match block.kind {
        BlockKind::Prompt => format!("> {}", text.trim()),
        BlockKind::Reply | BlockKind::Question => text.trim().to_string(),
        BlockKind::Tool | BlockKind::Command => {
            let fence = if text.contains("```") { "````" } else { "```" };
            let diff = if block.diff { "diff" } else { "" };
            format!("{fence}{diff}\n{}\n{fence}", text.trim_end())
        }
    }
}

/// A failed block as one message for another session: its text and the first file and line it names.
pub fn failure_message(block: &Block, text: &str) -> String {
    let errors: Vec<&str> = block.errors.iter().map(|(_, t)| t.as_str()).collect();
    let all = format!("{}\n{text}", errors.join("\n"));
    let place = LOCATION
        .as_ref()
        .and_then(|r| r.captures(&all))
        .and_then(|f| {
            Some(format!(
                "\nLocation: {}:{}",
                f.get(1)?.as_str(),
                f.get(2)?.as_str()
            ))
        })
        .unwrap_or_default();
    format!("This failed:\n\n{}{place}", markdown(block, text))
}

pub fn quote(text: &str) -> String {
    text.trim_end()
        .split('\n')
        .map(|line| format!("> {line}").trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The index of the block a row falls in, or of the closest one above it.
pub fn at_row(blocks: &[Block], row: usize) -> Option<usize> {
    blocks.iter().rposition(|block| block.start <= row)
}

/// The block start after (`direction` 1) or before (-1) `row`.
pub fn step(blocks: &[Block], row: usize, direction: i8) -> Option<&Block> {
    if direction > 0 {
        blocks.iter().find(|block| block.start > row)
    } else {
        blocks.iter().rev().find(|block| block.start < row)
    }
}

/// One row of the outline: a block, or with `error` its first error.
#[derive(Debug, Clone)]
pub struct Entry {
    pub block: usize,
    pub row: usize,
    pub error: bool,
    pub title: String,
    pub detail: Option<String>,
}

/// Prompts, commands with their outcome, errors and questions, those matching every word of `query`.
pub fn outline(blocks: &[Block], query: &str) -> Vec<Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut entries = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        if block.kind == BlockKind::Reply {
            continue;
        }
        entries.push(Entry {
            block: index,
            row: block.start,
            error: false,
            title: block.title.clone(),
            detail: block
                .detail
                .clone()
                .or_else(|| block.duration.map(format_duration)),
        });
        if let Some((row, text)) = block
            .errors
            .first()
            .filter(|_| block.kind != BlockKind::Prompt)
        {
            entries.push(Entry {
                block: index,
                row: *row,
                error: true,
                title: text.trim_start_matches(['✗', '✘', '×', ' ']).to_string(),
                detail: None,
            });
        }
    }
    entries.retain(|entry| {
        let block = &blocks[entry.block];
        let kind = if entry.error {
            "error".to_string()
        } else {
            format!("{:?}", block.kind)
        };
        let hay = format!(
            "{} {kind} {:?} {}",
            entry.title,
            block.status,
            entry.detail.as_deref().unwrap_or_default()
        )
        .to_lowercase();
        words.iter().all(|word| hay.contains(word))
    });
    entries
}

/// "14:02:31 · 3m ago", the text beside a line's edge.
pub fn line_time(at: u64, now: u64) -> String {
    use chrono::TimeZone as _;
    let clock = i64::try_from(at)
        .ok()
        .and_then(|at| chrono::Local.timestamp_millis_opt(at).single())
        .map(|time| time.format("%H:%M:%S").to_string())
        .unwrap_or_default();
    let seconds = now.saturating_sub(at) / 1000;
    let ago = match seconds {
        0..=4 => "just now".to_string(),
        5..=59 => format!("{seconds}s ago"),
        60..=3599 => format!("{}m ago", seconds / 60),
        3600..=86_399 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86_400),
    };
    format!("{clock} · {ago}")
}
