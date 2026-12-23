//! One line that says where a session is, read from its screen as Electron reads it: Claude Code's own "recap:" line,
//! else the first line of the last reply.

use regex::Regex;
use std::sync::LazyLock;

const MAX_RECAP: usize = 240;

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a fixed pattern")
}

static RECAP: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)^[\s*●•✻✶✽※⏺-]*(?:※\s*)?recap:\s*(.+)$"));
static REPLY: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*[●•✦⏺]\s+(.+)$"));
static TOOL_CALL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z][\w.-]*\(.*\)?\s*$"));
static INPUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*[❯›>](\s|$)"));
static NOTICE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^Remote Control\b"));
static TURN_OFF: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\s*\(turn off recaps?\b[^)]*\)\s*$"));
static LINK: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[([^\]]*)\]\([^)]*\)"));
static MARKS: LazyLock<Regex> = LazyLock::new(|| pattern(r"[*_`#>]+"));

fn clean(text: &str) -> String {
    let plain = TURN_OFF.replace(text, "");
    let plain: String = plain
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let plain = LINK.replace_all(&plain, "$1");
    let plain = MARKS.replace_all(&plain, "");
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if plain.chars().count() > MAX_RECAP {
        let cut: String = plain.chars().take(MAX_RECAP - 1).collect();
        format!("{cut}…")
    } else {
        plain
    }
}

/// The recap of a screen's rows, already in reading order; empty when the screen says nothing about it.
pub fn from_screen(lines: &[String]) -> String {
    for line in lines.iter().rev() {
        if let Some(found) = RECAP.captures(line) {
            return clean(&found[1]);
        }
    }
    // Below the input box is the agent's status line, never a reply.
    let end = lines
        .iter()
        .rposition(|line| INPUT.is_match(line))
        .unwrap_or(lines.len());
    for line in lines[..end].iter().rev() {
        let Some(found) = REPLY.captures(line) else {
            continue;
        };
        let text = clean(&found[1]);
        if !text.is_empty() && !TOOL_CALL.is_match(&text) && !NOTICE.is_match(&text) {
            return text;
        }
    }
    String::new()
}
