//! What the agent's screen and status line ask of the chat: a question, a menu, an approval or a usage limit.

use dawsha_status::prompt::{parse_menu_prompt, MenuPrompt};
use dawsha_status::StatusInfo;

/// The last rows of the screen a question is read from.
pub const SCREEN_ROWS: usize = 28;
const MENU_ROWS: usize = 24;
const KEY_GAP_MS: u64 = 70;
const DOWN: &[u8] = b"\x1b[B";

/// A question on screen, with the key that tells it from any other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub key: String,
    pub prompt: MenuPrompt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    /// When the limit resets, in milliseconds since 1970, when the agent says so.
    pub resets_at: Option<i64>,
}

/// What the last look at the active agent's pane found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Screen {
    pub working: bool,
    pub ended: bool,
    pub approval: bool,
    pub ask: Option<Ask>,
    /// A menu the chat cannot draw is open in the terminal.
    pub menu: bool,
    pub limit: Option<Limit>,
    /// The question already answered, so it is not answered twice.
    pub answered: Option<String>,
    /// The words typed into the question's "Something else" row.
    pub other: String,
    /// When to tell the person a usage limit has reset.
    pub reminder: Option<i64>,
    /// When a kept message was last typed in.
    pub released_at: Option<std::time::Instant>,
}

impl Screen {
    /// True when the box must not type into the agent.
    pub fn blocked(&self) -> bool {
        self.ended || self.approval || self.ask.is_some() || self.menu
    }
}

/// The last `rows` non-empty lines.
pub fn screen_tail(lines: &[String], rows: usize) -> String {
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |at| at + 1);
    lines[end.saturating_sub(rows)..end].join("\n")
}

/// The question and its choices, which tell one question from another.
pub fn ask_key(prompt: &MenuPrompt) -> String {
    let labels: Vec<&str> = prompt
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    format!("{}|{}", prompt.question, labels.join("|"))
}

pub fn read_ask(tail: &str) -> Option<Ask> {
    parse_menu_prompt(tail).map(|prompt| Ask {
        key: ask_key(&prompt),
        prompt,
    })
}

/// The keys that answer a question: the row's number, or for typed words the "something else" row, the words and Enter.
/// Each comes with how long to wait before the next.
pub fn ask_steps(number: u32, other: Option<&str>) -> Vec<(Vec<u8>, u64)> {
    let mut steps = Vec::new();
    if number <= 9 {
        steps.push((number.to_string().into_bytes(), KEY_GAP_MS));
    } else {
        steps.extend((1..number).map(|_| (DOWN.to_vec(), 20)));
        steps.push((b"\r".to_vec(), KEY_GAP_MS));
    }
    if let Some(words) = other {
        let words = words
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>();
        steps.push((words.into_bytes(), KEY_GAP_MS));
        steps.push((b"\r".to_vec(), KEY_GAP_MS));
    }
    steps
}

/// True when the screen shows a picker (a model list, a settings screen) the chat has no way to draw.
pub fn detect_terminal_menu(tail: &str) -> bool {
    let lines: Vec<&str> = tail
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let lines = &lines[lines.len().saturating_sub(MENU_ROWS)..];
    let hint = lines.iter().any(|line| {
        let line = line.to_lowercase();
        [
            "enter to confirm",
            "enter to select",
            "enter to choose",
            "enter to continue",
            "enter to apply",
            "press enter to",
            "esc to cancel",
            "esc to exit",
            "esc to go back",
            "esc to close",
            "esc to dismiss",
            "arrow keys",
            "↑↓",
            "↑/↓",
            "use ↑",
        ]
        .iter()
        .any(|words| line.contains(words))
    });
    if !hint {
        return false;
    }
    let mut numbered = 0;
    for line in lines {
        let row = line.trim_start_matches([' ', '│', '┃', '|']);
        if row.starts_with(['❯', '▸', '▶', '◉']) {
            return true;
        }
        let digits: String = row.chars().take_while(char::is_ascii_digit).collect();
        if (1..=2).contains(&digits.len()) && row[digits.len()..].starts_with(['.', ')']) {
            numbered += 1;
        }
    }
    numbered >= 2
}

/// The usage limit that stops the session: a window of the status line that is full and has not reset yet.
pub fn limit_of(status: Option<&StatusInfo>, now_ms: i64) -> Option<Limit> {
    status?
        .rate_limits
        .iter()
        .filter(|window| window.percent >= 100.0)
        .map(|window| {
            window.resets_at.map(|at| {
                let at = at as i64;
                if at < 1_000_000_000_000 {
                    at * 1_000
                } else {
                    at
                }
            })
        })
        .filter(|resets| resets.is_none_or(|at| at > now_ms))
        .map(|resets_at| Limit { resets_at })
        .max_by_key(|limit| limit.resets_at)
}
