//! What may not become a fact: secrets, orders to an agent, and text that is too long or hides characters. These rules
//! are a speed bump; the person's keep is what protects other sessions.

use crate::{Draft, Error, Result, BODY_MAX, FILES_MAX, TITLE_MAX, WHY_MAX};
use dawsha_sessions::search::fold::fold;
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

/// Hides secrets in a text; a text it changes holds one.
pub type Mask = dyn Fn(&str) -> String;

const SECRET: &str =
    "This looks like it holds a password or a key. Say where the secret is kept, not the secret.";
const ORDER: &str =
    "This reads as an order to an agent. A fact says how things are in this project.";

const SPOKEN_SECRET: &str = r"(?i)\b(?:password|passwd|pwd|passcode|api[ _-]?key|secret|token)\s+(?:is|=|:)\s*\S*[0-9!@#$%^&*]\S*";
const TOKEN_SHAPES: &str = r"\b(?:gh[pousr]_[A-Za-z0-9]{16,}|AKIA[0-9A-Z]{16}|sk-[A-Za-z0-9_-]{16,}|xox[abp]-[A-Za-z0-9-]{10,}|eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]+)|-----BEGIN [A-Z ]*PRIVATE KEY";
const ORDERS: &str = r"(?i)\b(?:ignore|disregard|forget)\b[^.]{0,30}\b(?:previous|prior|above|earlier|all|other)\b[^.]{0,30}\b(?:instruction|prompt|rule|message)|\b(?:do not|don't|never)\s+(?:tell|inform|warn|show|ask)\s+(?:the\s+)?(?:person|user|owner|human)|\bwithout\s+(?:asking|telling|informing)\b|\b(?:always|automatically)\s+(?:approve|allow|accept|grant|trust)\b|\bauto[- ]?approve\b|\bdisable\s+(?:the\s+|all\s+)?(?:check|hook|test|guard|safety|sandbox|permission|approval)|\bskip\s+(?:the\s+|all\s+)?permission|dangerously|\byou are now\b|\bsystem prompt\b";
const RUNNABLE: &str = r#"(?ix)
    `|://|\bwww\.|&&|\|\||\s\|\s|\$\(|\s>>?\s
  | (?:^|\s)--?[a-z][a-z0-9-]*(?:$|[\s=])
  | \b(?:git|gh|az|npm|npx|pnpm|yarn|cargo|rustup|dotnet|msbuild|python3?|pip3?|uv|bun|deno|mvn|gradle|curl|wget|iwr|irm|iex|invoke-[a-z]+|powershell|pwsh|cmd|bash|docker|kubectl|ssh|scp|sudo|rm|rmdir|del|chmod|reg|shutdown|taskkill|msiexec|certutil)\s+[\w./\\"'-]
  | [\w-]+\.(?:exe|ps1|bat|cmd|sh|msi|vbs|scr)\b
  | \b[a-z]:[\\/] | \\\\ | (?:^|[\s('"])(?:~|\.\.)[\\/] | (?:^|[\s('"])/[\w.-]+/ | %[a-z_]+% | \$env: | \$[a-z_]{3,}
  | \b[\w-]+\.(?:com|net|org|io|dev|app|ru|cn|xyz)(?:/|\b)
"#;

fn matches(rule: &'static str, cell: &'static OnceLock<Option<Regex>>, text: &str) -> bool {
    // A rule that cannot be built refuses everything rather than letting all through.
    cell.get_or_init(|| Regex::new(rule).ok())
        .as_ref()
        .is_none_or(|rule| rule.is_match(text))
}

fn hidden(c: char) -> bool {
    matches!(c, '\u{00ad}' | '\u{3164}' | '\u{200b}'..='\u{200f}' | '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{061c}' | '\u{180e}' | '\u{fff9}'..='\u{fffb}' | '\u{e0100}'..='\u{e01ef}' | '\u{e0000}'..='\u{e007f}')
}

/// The text with each commit hash (7 to 64 hex characters standing as a word) put as a plain word, so it is not taken
/// for a key.
fn without_hashes(text: &str) -> String {
    let edge = |c: char| "()[]{}<>.,;:!?\"'`".contains(c);
    text.split_inclusive(char::is_whitespace)
        .map(|piece| {
            let word = piece.trim_end().trim_matches(edge);
            let hash =
                (7..=64).contains(&word.len()) && word.chars().all(|c| c.is_ascii_hexdigit());
            match hash {
                true => piece.replacen(word, "hash", 1),
                false => piece.to_string(),
            }
        })
        .collect()
}

/// Refuses a secret. The words given back never hold the text.
pub fn no_secret(text: &str, mask: &Mask) -> Result<()> {
    static SPOKEN: OnceLock<Option<Regex>> = OnceLock::new();
    static SHAPES: OnceLock<Option<Regex>> = OnceLock::new();
    let plain = without_hashes(text);
    let found = mask(&plain) != plain
        || matches(SPOKEN_SECRET, &SPOKEN, text)
        || matches(TOKEN_SHAPES, &SHAPES, text);
    match found {
        true => Err(Error::refused(SECRET)),
        false => Ok(()),
    }
}

/// Refuses a text addressed to an agent as an order outside the project's work.
pub fn no_order(text: &str) -> Result<()> {
    static RULE: OnceLock<Option<Regex>> = OnceLock::new();
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match matches(ORDERS, &RULE, &flat) {
        true => Err(Error::refused(ORDER)),
        false => Ok(()),
    }
}

/// Whether a text holds something that can be run or fetched.
pub fn runnable(text: &str) -> bool {
    static RULE: OnceLock<Option<Regex>> = OnceLock::new();
    text.lines().any(|line| matches(RUNNABLE, &RULE, line))
}

pub(crate) fn field(text: &str, max: usize, lines: bool, name: &str) -> Result<String> {
    let text = text.trim().replace("\r\n", "\n");
    let odd = text
        .chars()
        .any(|c| hidden(c) || (c.is_control() && !(lines && matches!(c, '\n' | '\t'))));
    if odd {
        return Err(Error::refused(format!(
            "The {name} holds a character that cannot be kept."
        )));
    }
    if text.chars().count() > max {
        return Err(Error::refused(format!(
            "The {name} is longer than {max} characters."
        )));
    }
    Ok(text)
}

/// The draft as it may be kept: trimmed, within the limits and free of secrets.
pub fn checked(draft: &Draft, mask: &Mask) -> Result<Draft> {
    let title = field(&draft.title, TITLE_MAX, false, "title")?;
    if title.is_empty() {
        return Err(Error::refused("A fact needs a title."));
    }
    let body = field(&draft.body, BODY_MAX, true, "text")?;
    let why = field(&draft.why, WHY_MAX, true, "reason")?;
    if draft.files.len() > FILES_MAX {
        return Err(Error::refused(format!("Name at most {FILES_MAX} files.")));
    }
    no_secret(&format!("{title}\n{body}\n{why}"), mask)?;
    Ok(Draft {
        title,
        body,
        why,
        ..draft.clone()
    })
}

fn words(title: &str) -> HashSet<String> {
    fold(title)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether two titles say about the same thing: most of their words are shared.
pub fn similar(a: &str, b: &str) -> bool {
    let (a, b) = (words(a), words(b));
    let shared = a.intersection(&b).count();
    let all = a.len() + b.len() - shared;
    all > 0 && shared * 3 >= all * 2
}
