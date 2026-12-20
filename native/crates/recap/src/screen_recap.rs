//! The one-line recap of a session read from its terminal screen: Claude's own "recap:" line, else the first line of its last reply.

use regex::{Captures, Regex};
use std::sync::OnceLock;

const MAX_RECAP: usize = 240;

/// Claude's recap line, with the bullet or ※ that may come before it.
const RECAP_LINE: &str = r"(?i)^[\s*●•✻✶✽※⏺-]*(?:※\s*)?recap:\s*(.+)$";
/// A reply line: a bullet, then the text.
const REPLY_LINE: &str = r"^\s*[●•✦⏺]\s+(.+)$";
/// A tool call such as `Bash(npm test)`, which is not a reply.
const TOOL_CALL: &str = r"^[A-Za-z][A-Za-z0-9_.-]*\(.*\)?\s*$";
/// The agent's input line: Claude's ❯, Codex's ›, or a plain >.
const INPUT_LINE: &str = r"^\s*[❯›>](\s|$)";
/// Notices the agent prints with a bullet that are not part of its reply.
const NOTICE: &str = r"(?i)^Remote Control\b";
/// A line that is only a border or rule, such as the lines around Claude's input box.
const RULE_LINE: &str = r"^[\s─━═┄┈╌\-_|│]*$";
/// Three or more box-drawing or block characters in a row: a border, a rule or a divider.
const BORDER_RUN: &str = r"[─-▟]{3,}";
const TURN_OFF_HINT: &str = r"(?i)\s*\(turn off recaps?\b[^)]*\)\s*$";
const CONTROL: &str = r"[\x00-\x1f\x7f]";
const MARKDOWN_LINK: &str = r"\[([^\]]*)\]\([^)]*\)";
const MARKUP: &str = r"[*_`#>]+";

/// A screen pattern; a pattern that fails to compile matches nothing instead of panicking.
struct Pattern(Option<Regex>);

impl Pattern {
    fn new(source: &str) -> Self {
        Self(Regex::new(source).ok())
    }

    fn is_match(&self, text: &str) -> bool {
        self.0.as_ref().is_some_and(|regex| regex.is_match(text))
    }

    fn captures<'t>(&self, text: &'t str) -> Option<Captures<'t>> {
        self.0.as_ref()?.captures(text)
    }

    fn replace_all(&self, text: &str, with: &str) -> String {
        match &self.0 {
            Some(regex) => regex.replace_all(text, with).into_owned(),
            None => text.to_string(),
        }
    }
}

macro_rules! screen_regex {
    ($name:ident, $source:expr) => {
        fn $name() -> &'static Pattern {
            static CELL: OnceLock<Pattern> = OnceLock::new();
            CELL.get_or_init(|| Pattern::new($source))
        }
    };
}

screen_regex!(recap_line, RECAP_LINE);
screen_regex!(reply_line, REPLY_LINE);
screen_regex!(tool_call, TOOL_CALL);
screen_regex!(input_line, INPUT_LINE);
screen_regex!(notice, NOTICE);
screen_regex!(rule_line, RULE_LINE);
screen_regex!(border_run, BORDER_RUN);
screen_regex!(turn_off_hint, TURN_OFF_HINT);
screen_regex!(control, CONTROL);
screen_regex!(markdown_link, MARKDOWN_LINK);
screen_regex!(markup, MARKUP);
screen_regex!(whitespace, r"\s+");
screen_regex!(has_word, r"[\p{L}\p{N}]");

/// Whether a line is Claude's own recap line, ignoring surrounding spaces.
pub fn is_recap_line(text: &str) -> bool {
    recap_line().is_match(text.trim())
}

/// Plain text for a recap: no markup, control characters or turn-off hint, one line, at most 240 characters.
pub fn clean_recap(text: &str) -> String {
    let plain = turn_off_hint().replace_all(text, "");
    let plain = control().replace_all(&plain, " ");
    let plain = markdown_link().replace_all(&plain, "$1");
    let plain = markup().replace_all(&plain, "");
    let plain = whitespace().replace_all(&plain, " ");
    let plain = plain.trim();
    if plain.chars().count() > MAX_RECAP {
        let head: String = plain.chars().take(MAX_RECAP - 1).collect();
        format!("{head}…")
    } else {
        plain.to_string()
    }
}

/// A transient tool-only screen must not collapse the session's recap row.
pub fn keep_recap(previous: &str, screen: &str) -> String {
    match recap_from_screen(screen) {
        text if text.is_empty() => previous.to_string(),
        text => text,
    }
}

/// The recap a screen shows: the latest recap line, else the last reply above the status line; empty when neither is there.
pub fn recap_from_screen(screen: &str) -> String {
    let lines: Vec<&str> = screen.split('\n').collect();
    for line in lines.iter().rev() {
        if let Some(text) = recap_line()
            .captures(line)
            .and_then(|captures| captures.get(1))
        {
            return clean_recap(text.as_str());
        }
    }
    let end = prompt_index(&lines).unwrap_or(lines.len());
    for line in lines[..end].iter().rev() {
        let Some(captured) = reply_line()
            .captures(line)
            .and_then(|captures| captures.get(1))
        else {
            continue;
        };
        let text = clean_recap(captured.as_str());
        if !text.is_empty() && !tool_call().is_match(&text) && !notice().is_match(&text) {
            return text;
        }
    }
    String::new()
}

/// The agent's last output lines above its input box, without blank lines or border rules. With no input box, the whole screen counts.
pub fn output_lines(screen: &str, count: usize) -> Vec<String> {
    let cleaned: Vec<String> = screen.split('\n').map(strip_borders).collect();
    let end = prompt_index(&cleaned).unwrap_or(cleaned.len());
    let kept: Vec<String> = cleaned[..end]
        .iter()
        .filter(|line| !rule_line().is_match(line) && has_word().is_match(line))
        .cloned()
        .collect();
    let start = kept.len().saturating_sub(count);
    kept[start..].to_vec()
}

/// Border runs are removed wherever they are, since the terminal can join wrapped border rows into one line.
fn strip_borders(line: &str) -> String {
    let cleaned = border_run().replace_all(line, " ");
    if cleaned == line {
        line.to_string()
    } else {
        cleaned.trim().to_string()
    }
}

fn prompt_index(lines: &[impl AsRef<str>]) -> Option<usize> {
    lines
        .iter()
        .rposition(|line| input_line().is_match(line.as_ref()))
}
