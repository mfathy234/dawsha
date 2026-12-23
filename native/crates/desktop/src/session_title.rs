//! A session's short name, as the released app gives it: the person's own, else the agent's when it is short, else the
//! main clause of the first request.

use dawsha_agents::claude::title_info;
use dawsha_sessions::{agy_detail::agy_detail, codex_detail::codex_detail, sample::sample};
use dawsha_timeline::log_tail::LogAgent;
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

const MAX_CHARS: usize = 48;
const MAX_WORDS: usize = 6;
/// The most of a request looked at.
const PROMPT_MAX: usize = 96_000;
/// The most characters of a name the person gave inside the agent.
const OWN_MAX: usize = 120;

/// The name read from the log of one agent session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topic {
    /// The agent session it belongs to.
    pub of: String,
    pub title: String,
    /// The person gave it, so it is shown as it is.
    pub manual: bool,
}

type Rule = LazyLock<Option<Regex>>;

fn replaced(rule: &Rule, text: &str, with: &str) -> String {
    rule.as_ref().map_or_else(
        || text.to_string(),
        |regex| regex.replace_all(text, with).into_owned(),
    )
}

macro_rules! rule {
    ($name:ident, $pattern:expr) => {
        static $name: Rule = LazyLock::new(|| Regex::new($pattern).ok());
    };
}

rule!(REPORT, r"(?i)(?:^|[\\/])([\w-]+report)\.(?:html?|md|pdf)\b");
rule!(FENCED, r"(?s)```.*?(?:```|\z)|~~~.*?(?:~~~|\z)");
rule!(TICKED, r"`[^`]*(?:`|\z)");
rule!(QUOTED, r#""[^"\n]*"|“[^”\n]*”"#);
rule!(SINGLE, r"(^|[^\p{L}])'[^'\n]*'([^\p{L}]|$)");
rule!(LINK, r"(?i)\b(?:https?://|www\.)[^\s<>]+");
rule!(
    PLACE,
    r#"(?i)(?:[a-z]:[\\/]|\\\\)[^\s<>"']+|(?:^|\s)(?:\.{1,2}/|~?/)[^\s<>"']+"#
);
rule!(NESTED, r"\b[\w.-]+(?:[\\/][\w.@-]+)+\b");
rule!(BULLET, r"(?m)^\s*(?:[#>*+-]\s*)+");
rule!(SPACES, r"\s+");
rule!(
    OPENING,
    r"(?i)^(?:(?:can|could|would|will) you\b|please\b|i (?:need|want)(?: you)? to\b|help me\b|(?:based on (?:stage|staging|main|master)\s+)?(?:read|review|inspect) (?:this|the) repo(?:sitory)?\b)[\s,:-]*"
);
rule!(ANDS, r"(?i)^(?:and\s+)+");
rule!(
    READING,
    r"(?i)^(?:inspect|read|review|look at)\b.*?\band\s+((?:fix|add|update|remove|implement|build|test)\b)"
);
rule!(FINDING, r"(?i)\b(every|all) findings?\b");
rule!(SENTENCE, r"[.!?](?:\s|$)|[\r\n]");
rule!(ARTICLE, r"(?i)^(?:the|a|an|also|so)\s+");
rule!(TRAILING, r"[\p{P}\p{S}\s]+$");
rule!(
    FILLER,
    r"(?i)\s+(?:the|a|an|and|or|but|so|with|to|for|of|in|on|at|by|from|as|is|are|was|that|this|these|those|it|its|my|our|your|their|into|onto|than|then|when|while|which|who|because|since|after|before|instead)$"
);
rule!(
    CLAUSE,
    r"(?i)\s*(?:,|;|:|\s(?:so that|so|because|since|which|that|when|while|where|but|instead of|then)\s)"
);

/// Applies `change` until it changes nothing.
fn settle(text: String, change: impl Fn(&str) -> String) -> String {
    let next = change(&text);
    if next == text {
        text
    } else {
        settle(next, change)
    }
}

fn trim_end(text: &str) -> String {
    settle(replaced(&TRAILING, text, ""), |text| {
        replaced(&TRAILING, &replaced(&FILLER, text, ""), "")
    })
}

fn fit(text: &str, chars: usize, words: usize) -> Option<String> {
    let kept = text
        .split_whitespace()
        .take(words)
        .scan(0, |used, word| {
            let gap = usize::from(*used > 0);
            *used += word.chars().count() + gap;
            (*used <= chars).then_some(word)
        })
        .collect::<Vec<_>>()
        .join(" ");
    Some(trim_end(&kept)).filter(|kept| !kept.is_empty())
}

/// The text before the first match of a rule.
fn before<'a>(rule: &Rule, text: &'a str) -> &'a str {
    rule.as_ref()
        .and_then(|regex| regex.find(text))
        .map_or(text, |found| &text[..found.start()])
}

/// The main clause, when what stands before the first break is long enough to stand alone.
fn main_clause(text: &str) -> &str {
    let head = before(&CLAUSE, text).trim();
    if head.split_whitespace().count() >= 2 {
        head
    } else {
        text
    }
}

/// A short name for a request. Quoted text, code, links and paths never show in it.
pub fn short(prompt: &str) -> Option<String> {
    let report = REPORT
        .as_ref()
        .and_then(|regex| regex.captures(prompt))
        .map(|found| found[1].replace(['-', '_'], " "));
    let start: String = prompt.chars().take(PROMPT_MAX).collect();
    let bare = [&FENCED, &TICKED, &QUOTED]
        .into_iter()
        .fold(start, |text, rule| replaced(rule, &text, " "));
    let bare = replaced(&SINGLE, &bare, "$1 $2");
    let bare = [&LINK, &PLACE, &NESTED]
        .into_iter()
        .fold(bare, |text, rule| replaced(rule, &text, " "));
    let line = replaced(&SPACES, &replaced(&BULLET, &bare, ""), " ");
    let asked = settle(line.trim().to_string(), |text| {
        replaced(&OPENING, text, "").trim().to_string()
    });
    let asked = replaced(&READING, &replaced(&ANDS, &asked, ""), "$1");
    let asked = match report {
        Some(report) => replaced(&FINDING, &asked, &format!("$1 {report} finding")),
        None => asked,
    };
    let sentence = replaced(&ARTICLE, before(&SENTENCE, &asked).trim(), "");
    let text = trim_end(main_clause(&sentence));
    if !text.chars().any(char::is_alphanumeric) {
        return None;
    }
    let title = fit(&text, MAX_CHARS, MAX_WORDS)?;
    let mut letters = title.chars();
    let first = letters.next()?;
    Some(first.to_uppercase().chain(letters).collect())
}

/// The agent's own name when it is short, else one from the request.
fn inferred(name: Option<&str>, prompt: Option<&str>) -> Option<String> {
    let brief = |name: &&str| {
        name.chars().count() <= MAX_CHARS && name.split_whitespace().count() <= MAX_WORDS
    };
    name.map(str::trim)
        .filter(|name| !name.is_empty())
        .filter(brief)
        .map(str::to_string)
        .or_else(|| short(prompt.or(name)?))
}

/// Reads the name of session `of` from its log. `codex_name` finds the name Codex keeps for a session.
pub fn read(
    agent: LogAgent,
    of: &str,
    path: &Path,
    size: u64,
    codex_name: impl FnOnce(&str) -> Option<String>,
) -> Option<Topic> {
    let text = sample(path, size).ok()?.text;
    let topic = |title: String, manual| Topic {
        of: of.to_string(),
        title: title.chars().filter(|c| !c.is_control()).collect(),
        manual,
    };
    match agent {
        LogAgent::Claude => {
            // The sample is the head and the tail already, and a later title wins.
            let info = title_info(&text, "");
            let name = info.name.as_deref().map(str::trim);
            match info.name_source {
                Some("user") => name
                    .filter(|name| !name.is_empty())
                    .map(|name| topic(name.chars().take(OWN_MAX).collect(), true)),
                Some("ai") => {
                    inferred(name, info.first_prompt.as_deref()).map(|title| topic(title, false))
                }
                _ => info
                    .first_prompt
                    .as_deref()
                    .and_then(short)
                    .map(|title| topic(title, false)),
            }
        }
        LogAgent::Codex => {
            let prompt = codex_detail(&text, 1.0, true).first_prompt;
            inferred(codex_name(of).as_deref(), prompt.as_deref()).map(|title| topic(title, false))
        }
        LogAgent::Agy => agy_detail(&text, 1.0)
            .first_prompt
            .as_deref()
            .and_then(short)
            .map(|title| topic(title, false)),
    }
}

/// `title` with a number when `taken` already holds it.
pub fn unique(title: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(title) {
        return title.to_string();
    }
    (2..)
        .map(|number| {
            let number = format!(" {number}");
            let room = MAX_CHARS - number.len();
            let start = fit(title, room, MAX_WORDS - 1).unwrap_or_else(|| "Session".into());
            start + &number
        })
        .find(|title| !taken(title))
        .unwrap_or_default()
}
