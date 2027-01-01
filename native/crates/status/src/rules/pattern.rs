//! Compiled rule patterns, the text each region of a screen yields, and evaluation of matchers against it.

use super::model::{AgentRule, Evidence, Matcher, Region};
use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

const MAX_LINE_CHARS: usize = 500;
const MAX_REGION_CHARS: usize = 8_000;
const EVIDENCE_LINES: usize = 8;
const DEFAULT_ANCHOR: &str = r"^[─━╌-]{3,}[^\n]*$";
const DEFAULT_FLAGS: &str = "im";

static ANSI: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").ok());
static CACHE: Mutex<Option<HashMap<String, Pattern>>> = Mutex::new(None);

/// A compiled pattern. Plain patterns use the `regex` crate; lookaround needs `fancy-regex`.
#[derive(Clone, Debug)]
pub enum Pattern {
    Plain(Regex),
    Fancy(FancyRegex),
}

impl Pattern {
    fn is_match(&self, text: &str) -> bool {
        match self {
            Pattern::Plain(regex) => regex.is_match(text),
            Pattern::Fancy(regex) => regex.is_match(text).unwrap_or(false),
        }
    }
}

/// Compiles a pattern with the `i`, `m` and `s` flags. Returns the reason when neither engine accepts it.
pub fn compile(source: &str, flags: &str) -> Result<Pattern, String> {
    let prefix: String = flags
        .chars()
        .filter(|c| matches!(c, 'i' | 'm' | 's'))
        .collect();
    let full = if prefix.is_empty() {
        source.to_string()
    } else {
        format!("(?{prefix}){source}")
    };
    match Regex::new(&full) {
        Ok(regex) => Ok(Pattern::Plain(regex)),
        Err(plain_error) => FancyRegex::new(&full)
            .map(Pattern::Fancy)
            .map_err(|_| plain_error.to_string()),
    }
}

fn lock_cache() -> MutexGuard<'static, Option<HashMap<String, Pattern>>> {
    CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The compiled pattern for a source and flags, compiled once and reused. `None` when it does not compile.
pub fn cached(source: &str, flags: &str) -> Option<Pattern> {
    let key = format!("{flags}/{source}");
    let mut guard = lock_cache();
    let map = guard.get_or_insert_with(HashMap::new);
    if let Some(pattern) = map.get(&key) {
        return Some(pattern.clone());
    }
    let pattern = compile(source, flags).ok()?;
    map.insert(key, pattern.clone());
    Some(pattern)
}

/// The last `max` characters of a text.
pub fn last_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        text.to_string()
    } else {
        text.chars().skip(count - max).collect()
    }
}

/// The screen as lines: escape codes removed, carriage returns dropped, trailing spaces trimmed and long lines cut.
pub fn screen_lines(text: &str) -> Vec<String> {
    let stripped = match ANSI.as_ref() {
        Some(ansi) => ansi.replace_all(text, "").into_owned(),
        None => text.to_string(),
    };
    stripped
        .replace('\r', "")
        .split('\n')
        .map(|line| line.trim_end().chars().take(MAX_LINE_CHARS).collect())
        .collect()
}

/// Where a side column can start: further left, a bar belongs to the conversation.
const SIDE_COLUMN_FROM: usize = 20;

/// The conversation's own part of each line. Codex can open a second column beside it, for its helpers or a document,
/// and the words there would end up on the status line.
pub fn main_column(lines: Vec<String>) -> Vec<String> {
    let mut bars: HashMap<usize, usize> = HashMap::new();
    for line in &lines {
        for (at, _) in line
            .chars()
            .enumerate()
            .filter(|(at, sign)| *at >= SIDE_COLUMN_FROM && *sign == '│')
        {
            *bars.entry(at).or_default() += 1;
        }
    }
    // The leftmost bar that runs down most of the screen.
    let edge = bars
        .into_iter()
        .filter(|(_, rows)| *rows >= 3 && rows * 2 > lines.len())
        .map(|(at, _)| at)
        .min();
    let Some(edge) = edge else {
        return lines;
    };
    lines
        .iter()
        .map(|line| {
            let own: String = line.chars().take(edge).collect();
            own.trim_end().to_string()
        })
        .collect()
}

/// The text a rule reads from its region, bounded to the last characters of the region.
pub fn region_text(rule: &AgentRule, title: &str, lines: &[String]) -> String {
    match &rule.region {
        Region::Title => title.to_string(),
        Region::BottomLines(count) => {
            let kept: Vec<&str> = lines
                .iter()
                .map(String::as_str)
                .filter(|line| !line.trim().is_empty())
                .collect();
            let start = kept.len().saturating_sub(*count);
            last_chars(&kept[start..].join("\n"), MAX_REGION_CHARS)
        }
        Region::AfterLastRule => {
            let anchor = rule.anchor.as_deref().unwrap_or(DEFAULT_ANCHOR);
            let start = match cached(anchor, "m") {
                Some(pattern) => lines
                    .iter()
                    .rposition(|line| pattern.is_match(line))
                    .map_or(0, |index| index + 1),
                None => 0,
            };
            last_chars(&lines[start..].join("\n"), MAX_REGION_CHARS)
        }
        Region::Recent => last_chars(&lines.join("\n"), MAX_REGION_CHARS),
    }
}

/// Whether a matcher holds for a text. Missing parts pass; a regex without flags uses `im`.
/// Compiles (and caches) every pattern in the matcher, so a rule's time budget measures matching
/// only: the first compile can take longer than the budget on a slow machine or a debug build.
pub fn prepare(matcher: &Matcher) {
    if let Some(source) = &matcher.regex {
        let _ = cached(source, matcher.flags.as_deref().unwrap_or(DEFAULT_FLAGS));
    }
    for child in matcher.all.iter().chain(matcher.any.iter()).flatten() {
        prepare(child);
    }
    if let Some(inner) = &matcher.not {
        prepare(inner);
    }
}

pub fn matches(matcher: &Matcher, text: &str) -> bool {
    if let Some(needle) = &matcher.contains {
        if !text.to_lowercase().contains(&needle.to_lowercase()) {
            return false;
        }
    }
    if let Some(source) = &matcher.regex {
        let flags = matcher.flags.as_deref().unwrap_or(DEFAULT_FLAGS);
        match cached(source, flags) {
            Some(pattern) if pattern.is_match(text) => {}
            _ => return false,
        }
    }
    if let Some(children) = &matcher.all {
        if !children.iter().all(|child| matches(child, text)) {
            return false;
        }
    }
    if let Some(children) = &matcher.any {
        if !children.iter().any(|child| matches(child, text)) {
            return false;
        }
    }
    if let Some(inner) = &matcher.not {
        if matches(inner, text) {
            return false;
        }
    }
    true
}

fn leaves(matcher: &Matcher) -> Vec<&Matcher> {
    let children: Vec<&Matcher> = matcher
        .all
        .iter()
        .flatten()
        .chain(matcher.any.iter().flatten())
        .collect();
    if children.is_empty() {
        return vec![matcher];
    }
    children.into_iter().flat_map(leaves).collect()
}

/// The last eight non-blank lines of a region and the first of them a rule's leaf matcher found.
pub fn evidence_of(rule: &AgentRule, text: &str) -> Evidence {
    let filled: Vec<String> = text
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .map(str::to_string)
        .collect();
    let start = filled.len().saturating_sub(EVIDENCE_LINES);
    let lines = filled[start..].to_vec();
    let wanted: Vec<&Matcher> = rule
        .matchers
        .iter()
        .flat_map(leaves)
        .filter(|leaf| leaf.contains.is_some() || leaf.regex.is_some())
        .collect();
    let highlight = lines
        .iter()
        .position(|line| wanted.iter().any(|leaf| matches(leaf, line)));
    Evidence { lines, highlight }
}
