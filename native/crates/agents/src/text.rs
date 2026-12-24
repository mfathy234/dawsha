//! Readable previews of what a person typed and what an agent answered: harness markup and markdown removed, cut to a length.

use dawsha_timeline::transcript::clean_text;
use regex::Regex;
use std::sync::OnceLock;

/// Only the start of a message matters for a preview, so long pastes are never cleaned whole.
const RAW_MAX: usize = 6000;
/// The longest first prompt a preview keeps.
pub const PREVIEW_PROMPT_MAX: usize = 420;
/// The longest reply a preview keeps.
pub const PREVIEW_REPLY_MAX: usize = 520;

/// Blocks the harness injects around or instead of what the person typed.
const DROPPED_BLOCKS: [&str; 16] = [
    "system-reminder",
    "local-command-caveat",
    "local-command-stdout",
    "local-command-stderr",
    "bash-input",
    "bash-stdout",
    "bash-stderr",
    "task-notification",
    "user-prompt-submit-hook",
    "environment_context",
    "ide_opened_file",
    "ide_selection",
    "ide_diagnostics",
    "command-message",
    "user_instructions",
    "INSTRUCTIONS",
];

const NOT_A_REQUEST: [&str; 7] = [
    r"^\[Request interrupted",
    r"^Caveat:",
    r"^This session is being continued from a previous conversation",
    r"^Base directory for this skill:",
    r"^# AGENTS\.md instructions\b",
    r"^\[Dawsha relay\]",
    r"^<(?:turn_aborted|permissions instructions)",
];

const AUTOMATED: [(&str, &str); 2] = [
    (
        r"^Below is a conversation log from a Claude Code coding session\.",
        "Automatic summary of an earlier session",
    ),
    (
        r"^The following is the Codex agent history whose request action you are assessing",
        "Automatic safety review of a command",
    ),
];

static DROP_BLOCK: OnceLock<Vec<Regex>> = OnceLock::new();
static COMMAND: OnceLock<Option<Regex>> = OnceLock::new();
static PASTED: OnceLock<Option<Regex>> = OnceLock::new();
static IMAGE: OnceLock<Option<Regex>> = OnceLock::new();
static FENCE: OnceLock<Option<Regex>> = OnceLock::new();
static TABLE_RULE: OnceLock<Option<Regex>> = OnceLock::new();
static BULLET: OnceLock<Option<Regex>> = OnceLock::new();
static HEADING: OnceLock<Option<Regex>> = OnceLock::new();
static QUOTE: OnceLock<Option<Regex>> = OnceLock::new();
static LINK: OnceLock<Option<Regex>> = OnceLock::new();
static EMPHASIS: OnceLock<Option<Regex>> = OnceLock::new();
static CODE_SPAN: OnceLock<Option<Regex>> = OnceLock::new();
static TABLE_EDGE: OnceLock<Option<Regex>> = OnceLock::new();
static TABLE_CELL: OnceLock<Option<Regex>> = OnceLock::new();
static SPACES: OnceLock<Option<Regex>> = OnceLock::new();
static CODE_RUNS: OnceLock<Option<Regex>> = OnceLock::new();
static LETTER_OR_DIGIT: OnceLock<Option<Regex>> = OnceLock::new();
static NOT_REQUEST_SLOTS: OnceLock<Vec<Regex>> = OnceLock::new();
static AUTOMATED_SLOTS: OnceLock<Vec<Regex>> = OnceLock::new();

fn compiled<'a>(slot: &'a OnceLock<Option<Regex>>, pattern: &str) -> Option<&'a Regex> {
    slot.get_or_init(|| Regex::new(pattern).ok()).as_ref()
}

fn replace_with(text: &str, slot: &OnceLock<Option<Regex>>, pattern: &str, with: &str) -> String {
    match compiled(slot, pattern) {
        Some(re) => re.replace_all(text, with).into_owned(),
        None => text.to_string(),
    }
}

fn matches(text: &str, slot: &OnceLock<Option<Regex>>, pattern: &str) -> bool {
    compiled(slot, pattern).is_some_and(|re| re.is_match(text))
}

fn drop_blocks(text: &str) -> String {
    let rules = DROP_BLOCK.get_or_init(|| {
        DROPPED_BLOCKS
            .iter()
            .filter_map(|name| {
                Regex::new(&format!(
                    r"(?i)<{}\b[^>]*>[\s\S]*?(?:</{}>|$)",
                    regex::escape(name),
                    regex::escape(name)
                ))
                .ok()
            })
            .collect()
    });
    rules.iter().fold(text.to_string(), |acc, re| {
        re.replace_all(&acc, " ").into_owned()
    })
}

fn command_text(text: &str) -> String {
    let Some(re) = compiled(
        &COMMAND,
        r"(?i)<command-name>\s*([^<]*?)\s*</command-name>(?:\s*<command-message>[\s\S]*?</command-message>)?(?:\s*<command-args>([\s\S]*?)</command-args>)?",
    ) else {
        return text.to_string();
    };
    re.replace_all(text, |caps: &regex::Captures| {
        let args = caps.get(2).map(|m| m.as_str().trim()).unwrap_or("");
        if args.is_empty() {
            " ".to_string()
        } else {
            format!("{} {}", &caps[1], args)
        }
    })
    .into_owned()
}

fn is_table_rule(line: &str) -> bool {
    matches(
        line,
        &TABLE_RULE,
        r"^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$",
    )
}

fn markdown_line(line: &str) -> String {
    let bullet =
        compiled(&BULLET, r"^\s*(?:[-*+•]|\d+[.)])\s+(.*)$").and_then(|re| re.captures(line));
    let raw = bullet
        .as_ref()
        .and_then(|caps| caps.get(1))
        .map_or(line, |m| m.as_str());
    let mut body = replace_with(raw, &HEADING, r"^\s*#{1,6}\s+", "");
    body = replace_with(&body, &QUOTE, r"^\s*>\s?", "");
    body = replace_with(&body, &LINK, r"!?\[([^\]]*)\]\((?:<[^>]*>|[^)]*)\)", "$1");
    body = compiled(&EMPHASIS, r"\*\*([^*]+)\*\*|__([^_]+)__").map_or(body.clone(), |re| {
        re.replace_all(&body, |caps: &regex::Captures| {
            caps.get(1)
                .or(caps.get(2))
                .map_or("", |m| m.as_str())
                .to_string()
        })
        .into_owned()
    });
    body = replace_with(&body, &CODE_SPAN, r"`([^`]*)`", "$1");
    body = replace_with(&body, &TABLE_EDGE, r"^\s*\||\|\s*$", "");
    body = replace_with(&body, &TABLE_CELL, r"\s*\|\s*", " · ");
    let body = body.trim().to_string();
    if bullet.is_some() && !body.is_empty() {
        format!("• {body}")
    } else {
        body
    }
}

/// One readable paragraph: harness markup, ANSI and markdown syntax gone, whitespace collapsed.
pub fn flatten_text(raw: &str) -> String {
    let head: String = raw.chars().take(RAW_MAX).collect();
    let mut text = clean_text(&head);
    text = drop_blocks(&text);
    text = command_text(&text);
    text = replace_with(&text, &PASTED, r"(?i)</?pasted_content\b[^>]*>", " ");
    text = replace_with(&text, &IMAGE, r"(?i)\[Image(?: #\d+|: [^\]]*)\]", " ");
    text = replace_with(&text, &FENCE, r"```[^\n]*\n[\s\S]*?(?:```|$)", " [code] ");
    let lines: Vec<String> = text
        .split('\n')
        .filter(|line| !is_table_rule(line))
        .map(markdown_line)
        .filter(|line| !line.is_empty())
        .collect();
    let joined = lines.join(" ");
    let spaced = replace_with(&joined, &SPACES, r"\s+", " ");
    replace_with(&spaced, &CODE_RUNS, r"(\[code\]\s*)+", "[code] ")
        .trim()
        .to_string()
}

/// Cuts at a word boundary and says so: at most `limit` characters, ending in an ellipsis when cut.
pub fn clip_words(text: &str, limit: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_string();
    }
    let space = (0..=limit).rev().find(|&i| chars.get(i) == Some(&' '));
    let end = match space {
        Some(at) if at * 5 >= limit * 3 => at,
        _ => limit,
    };
    let head: String = chars.iter().take(end).collect();
    let trimmed = head.trim_end_matches(|c: char| c.is_whitespace() || ",;:(-–—".contains(c));
    format!("{trimmed}…")
}

/// The first thing the person actually asked, or None for messages that only look like prompts.
pub fn real_prompt(raw: &str) -> Option<String> {
    let head: String = raw.trim_start().chars().take(400).collect();
    if not_a_request(&head) {
        return None;
    }
    if let Some(label) = automated_label(&head) {
        return Some(label.to_string());
    }
    let text = flatten_text(raw);
    if text.is_empty() || text.starts_with('<') || not_a_request(&text) {
        return None;
    }
    Some(clip_words(&text, PREVIEW_PROMPT_MAX))
}

/// A reply with words in it; empty turns and bare tool-call turns come back None.
pub fn real_reply(raw: &str) -> Option<String> {
    let text = flatten_text(raw);
    let words_only = text.replace("[code]", "");
    if matches(&words_only, &LETTER_OR_DIGIT, r"[\p{L}\p{N}]") {
        Some(clip_words(&text, PREVIEW_REPLY_MAX))
    } else {
        None
    }
}

/// Sessions another tool started (summaries, safety reviews); the resume list hides them unless asked.
pub fn is_automatic_session(first_prompt: Option<&str>) -> bool {
    first_prompt.is_some_and(|prompt| AUTOMATED.iter().any(|(_, label)| *label == prompt))
}

fn not_a_request(head: &str) -> bool {
    let rules = NOT_REQUEST_SLOTS.get_or_init(|| {
        NOT_A_REQUEST
            .iter()
            .filter_map(|pattern| Regex::new(&format!("(?i){pattern}")).ok())
            .collect()
    });
    rules.iter().any(|re| re.is_match(head))
}

fn automated_label(head: &str) -> Option<&'static str> {
    let rules = AUTOMATED_SLOTS.get_or_init(|| {
        AUTOMATED
            .iter()
            .filter_map(|(pattern, _)| Regex::new(&format!("(?i){pattern}")).ok())
            .collect()
    });
    rules
        .iter()
        .position(|re| re.is_match(head))
        .and_then(|index| AUTOMATED.get(index))
        .map(|(_, label)| *label)
}
