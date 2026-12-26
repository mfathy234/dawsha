//! Reads the permission prompt on an agent's screen the way Dawsha 1 does.

use dawsha_status::prompt::{command_box, one_line, CommandBox};
use dawsha_status::rules::detect_permission_prompt;
use regex::Regex;
use std::sync::LazyLock;

const MAX_TEXT: usize = 1500;
const MAX_SUMMARY: usize = 120;
const TAIL_LINES: usize = 18;
const CONTEXT_LINES: usize = 6;
const HEADER_WINDOW: usize = 14;

type Pattern = LazyLock<Option<Regex>>;

macro_rules! pattern {
    ($name:ident, $source:expr) => {
        static $name: Pattern = LazyLock::new(|| Regex::new($source).ok());
    };
}

pattern!(OPTION_LINE, r"^\W{0,3}\d\.\s+\S");
pattern!(HINT_LINE, r"[Ee]sc to cancel");
pattern!(YES_LINE, r"\b1\.\s+Yes\b");
pattern!(
    COMMAND_HEADER,
    r"(?i)\b(Bash command|run the following command|run this command|Run shell command|Allow execution|wants to run|Shell command)\b"
);
pattern!(
    EDIT_HEADER,
    r"(?i)\b(Edit file|Create file|Write file|Update file|Overwrite file|make (?:this|the following) edits?|Apply (?:this )?(?:change|patch)|edit to|wants to (?:edit|create|write)|Do you want to (?:create|overwrite|write))\b"
);
pattern!(CURSOR_OPTION, r"^[❯›▶●◉>]\s*(\d)\.\s+(.*)$");
pattern!(
    ALLOW_ONCE,
    r"(?i)^(Yes|Allow once|Yes, proceed|Yes, just this once)\b"
);
pattern!(
    BROAD,
    r"(?i)(don'?t ask|do not ask|always|all edits|allow all|this session|every time|and allow|remember|from now on)"
);
pattern!(
    QUESTION,
    r"(?i)Do you want to|Would you like to|Allow |Apply this"
);
pattern!(EXTENSION, r"[A-Za-z0-9_-]\.[A-Za-z0-9]{1,8}$");
pattern!(CONFIG_DIR, r"(^|/)\.(github|claude|git|husky|vscode)/");
pattern!(
    CONFIG_FILE,
    r"(^|/)(\.npmrc|makefile|\.gitlab-ci\.ya?ml|package\.json|package-lock\.json|yarn\.lock|pnpm-lock\.yaml|bun\.lockb?|cargo\.lock|poetry\.lock|gemfile\.lock|composer\.lock|go\.sum|jenkinsfile|dockerfile)$|\.(sh|ps1|bat|cmd|ya?ml)$|(^|/)\.env([./].*)?$"
);

fn is(pattern: &Pattern, line: &str) -> bool {
    pattern.as_ref().is_some_and(|regex| regex.is_match(line))
}

/// What a prompt asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    /// Run a command.
    Command,
    /// Change a file.
    Edit,
    /// A question or plan.
    Other,
}

impl PromptKind {
    /// The name the phone page knows.
    pub fn name(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Edit => "edit",
            Self::Other => "other",
        }
    }
}

/// One permission prompt read from the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptCard {
    /// The highlighted option allows exactly once.
    pub allow_once: bool,
    /// Part of the prompt does not fit, so the phone cannot show all of it.
    pub truncated: bool,
    /// The prompt's text.
    pub text: String,
    /// What it asks for.
    pub kind: PromptKind,
    /// The command or file, in one line.
    pub summary: String,
}

/// Classifies prompt text by whichever header comes first.
pub fn classify(text: &str) -> PromptKind {
    let at = |pattern: &Pattern| {
        pattern
            .as_ref()
            .and_then(|regex| regex.find(text))
            .map(|found| found.start())
    };
    match (at(&COMMAND_HEADER), at(&EDIT_HEADER)) {
        (Some(command), Some(edit)) if command <= edit => PromptKind::Command,
        (_, Some(_)) => PromptKind::Edit,
        (Some(_), None) => PromptKind::Command,
        (None, None) => PromptKind::Other,
    }
}

fn clean_lines(tail: &str) -> Vec<&str> {
    let edge = |c: char| c.is_whitespace() || "│┃╭╮╰╯─━".contains(c);
    let lines = tail
        .lines()
        .map(|line| line.trim_matches(edge))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>();
    let start = lines.len().saturating_sub(TAIL_LINES);
    lines.into_iter().skip(start).collect()
}

/// Reads the prompt at the bottom of `tail`, or None when there is no "1. Yes" prompt.
pub fn extract(tail: &str, agent: &str) -> Option<PromptCard> {
    if !detect_permission_prompt(tail, agent) {
        return None;
    }
    let lines = clean_lines(tail);
    let yes = lines.iter().rposition(|line| is(&YES_LINE, line))?;
    let end = lines
        .iter()
        .rposition(|line| is(&OPTION_LINE, line) || is(&HINT_LINE, line))
        .map_or(yes, |end| end.max(yes));
    let window = yes.saturating_sub(HEADER_WINDOW);
    let header = lines
        .get(window..yes)?
        .iter()
        .position(|line| is(&COMMAND_HEADER, line) || is(&EDIT_HEADER, line));
    let start = header.map_or_else(|| yes.saturating_sub(CONTEXT_LINES), |at| window + at);
    let block = lines.get(start..=end)?;
    let shown = command_box(tail);
    let box_text = block.join("\n");
    let kind = classify(&box_text);
    // The command alone, without the box around it and the agent's description above it.
    let joined = match &shown {
        Some(CommandBox::Whole(command)) => command.clone(),
        _ => box_text,
    };
    let length = joined.chars().count();
    let truncated = header.is_none() || length > MAX_TEXT || shown == Some(CommandBox::Cut);
    let text = if length > MAX_TEXT {
        let skip = length - (MAX_TEXT - 1);
        format!("…{}", joined.chars().skip(skip).collect::<String>())
    } else {
        joined
    };
    Some(PromptCard {
        allow_once: allows_once(lines.get(yes..=end)?),
        truncated,
        summary: match shown {
            // The command itself, not the agent's description above it.
            Some(CommandBox::Whole(command)) => cap(&one_line(&command)),
            _ => summarize(block, kind),
        },
        text,
        kind,
    })
}

fn allows_once(options: &[&str]) -> bool {
    options
        .iter()
        .find_map(|line| CURSOR_OPTION.as_ref()?.captures(line))
        .is_some_and(|found| {
            let number = found.get(1).map_or("", |m| m.as_str());
            let label = found.get(2).map_or("", |m| m.as_str()).replace('’', "'");
            number == "1" && is(&ALLOW_ONCE, &label) && !is(&BROAD, &label)
        })
}

fn cap(value: &str) -> String {
    if value.chars().count() <= MAX_SUMMARY {
        return value.to_owned();
    }
    let short = value.chars().take(MAX_SUMMARY - 1).collect::<String>();
    format!("{short}…")
}

fn summarize(lines: &[&str], kind: PromptKind) -> String {
    if kind == PromptKind::Command {
        let body = lines
            .iter()
            .skip_while(|line| !is(&COMMAND_HEADER, line))
            .skip(1)
            .find(|line| !is(&QUESTION, line) && !is(&OPTION_LINE, line));
        if let Some(body) = body {
            let body = body.strip_prefix(['$', '>']).unwrap_or(body);
            return cap(body.trim());
        }
    }
    if kind == PromptKind::Edit {
        let path = lines
            .iter()
            .flat_map(|line| paths(line))
            .find(|token| token.contains(['\\', '/']) || is(&EXTENSION, token));
        if let Some(path) = path {
            return cap(&format!("Edit {path}"));
        }
    }
    let question = lines.iter().rposition(|line| is(&QUESTION, line));
    let pick = match question {
        Some(at) if at > 0 => lines.get(at - 1),
        _ => lines.first(),
    };
    cap(pick.map_or("", |line| line.trim()))
}

fn paths(text: &str) -> Vec<&str> {
    text.split(|c: char| c.is_whitespace() || "\"'`(),;<>[]{}=".contains(c))
        .filter_map(|raw| {
            let marked = raw.trim_start_matches(['+', '-', '*']);
            let starts_path =
                |c: char| c == '.' || c == '/' || c == '~' || c == '_' || c.is_alphanumeric();
            let token = if marked.starts_with(starts_path) {
                marked
            } else {
                raw
            };
            let token = token.trim_end_matches([':', '?', '!', '.']);
            let length = token.chars().count();
            let dotfile = token
                .strip_prefix('.')
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic()));
            let path = token.contains(['\\', '/']) || is(&EXTENSION, token) || dotfile;
            ((2..=260).contains(&length) && !token.contains("://") && path).then_some(token)
        })
        .collect()
}

fn normalize(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn outside(path: &str, folder: Option<&str>) -> bool {
    let path = normalize(path);
    if path.split('/').any(|part| part == "..") {
        return true;
    }
    let drive = path.get(1..3) == Some(":/");
    if !(drive || path.starts_with('/') || path.starts_with('~')) {
        return false;
    }
    let Some(folder) = folder else {
        return true;
    };
    let root = normalize(folder);
    path != root && !path.starts_with(&format!("{root}/"))
}

/// Why an edit may not be allowed from a phone: "outside-project" or "config". Best effort, from
/// the paths the prompt prints; commands are not checked.
pub fn edit_restriction(card: &PromptCard, folder: Option<&str>) -> Option<&'static str> {
    if card.kind == PromptKind::Command {
        return None;
    }
    let found = paths(&card.text);
    if found.iter().any(|path| outside(path, folder)) {
        return Some("outside-project");
    }
    let config = |path: &&str| {
        let path = normalize(path);
        is(&CONFIG_DIR, &path) || is(&CONFIG_FILE, &path)
    };
    found.iter().any(config).then_some("config")
}
