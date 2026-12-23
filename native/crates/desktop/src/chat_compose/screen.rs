//! What the agent's screen and status line ask of the chat: a question, a menu, an approval or a usage limit.

use super::ask::{Ask, Pick};
use dawsha_status::prompt::{parse_permission_detail, PermissionOptionKind};
use dawsha_status::StatusInfo;

/// The last rows of the screen a question is read from.
pub const SCREEN_ROWS: usize = 28;
const MENU_ROWS: usize = 24;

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
    /// The approval being asked for, when it can be read off the screen.
    pub permission: Option<Permission>,
    pub ask: Option<Ask>,
    /// A menu the chat cannot draw is open in the terminal.
    pub menu: bool,
    pub limit: Option<Limit>,
    /// The question already answered, so it is not answered twice.
    pub answered: Option<String>,
    /// What is chosen so far, one for each question.
    pub picks: Vec<Pick>,
    /// When to tell the person a usage limit has reset.
    pub reminder: Option<i64>,
}

impl Screen {
    /// True when the box must not type into the agent.
    pub fn blocked(&self) -> bool {
        self.ended || self.approval || self.ask.is_some() || self.menu
    }
}

/// An approval the agent waits for, as its screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permission {
    pub tool: String,
    /// The whole prompt, line for line. An answer is only sent while the screen still shows exactly this.
    pub text: String,
    /// Enter allows it: the highlighted row is the one that allows once.
    pub allow: bool,
    /// The row that allows it from now on.
    pub always: Option<u32>,
}

/// The prompt box at the foot of the screen, read for what it asks.
pub fn permission_of(tail: &str) -> Permission {
    let lines: Vec<&str> = tail.lines().map(str::trim_end).collect();
    let asked = lines
        .iter()
        .rposition(|line| line.contains('?'))
        .unwrap_or(0);
    let top = lines[..asked].iter().rposition(|line| {
        let line = line.trim();
        line.starts_with('\u{256d}') || (line.len() > 8 && line.chars().all(|c| c == '\u{2500}'))
    });
    let shown: Vec<&str> = lines[top.map_or(0, |at| at + 1)..]
        .iter()
        .filter_map(|line| inside_frame(line))
        .collect();
    let text = shown.join("\n").trim_matches('\n').to_string();
    let detail = parse_permission_detail(tail);
    let number = |kind| {
        detail
            .options
            .iter()
            .find(|o| o.kind == kind)
            .map(|o| o.number)
    };
    let highlighted = lines.iter().rev().find_map(|line| {
        let row = line.trim_start_matches([' ', '\u{2502}', '\u{2503}', '|']);
        let row = row.strip_prefix(['\u{276f}', '\u{203a}', '>', '\u{25b8}', '\u{25b6}'])?;
        let digits: String = row
            .trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse::<u32>().ok()
    });
    Permission {
        allow: highlighted.is_none_or(|row| Some(row) == number(PermissionOptionKind::Once)),
        always: number(PermissionOptionKind::Always).filter(|n| *n < 10),
        tool: detail.tool,
        text,
    }
}

/// A row without the frame drawn round the question; nothing for a row that is only frame.
fn inside_frame(line: &str) -> Option<&str> {
    let row = line.trim();
    if row.chars().count() > 1
        && row
            .chars()
            .all(|c| "\u{256d}\u{256e}\u{2570}\u{256f}\u{2500}".contains(c))
    {
        return None;
    }
    let Some(inner) = row.strip_prefix('\u{2502}') else {
        return Some(line);
    };
    let inner = inner.strip_suffix('\u{2502}').unwrap_or(inner);
    Some(inner.strip_prefix(' ').unwrap_or(inner).trim_end())
}

/// The last `rows` non-empty lines.
pub fn screen_tail(lines: &[String], rows: usize) -> String {
    last_rows(lines, rows).join("\n")
}

/// The last `rows` rows down to the last one with text.
pub fn last_rows(lines: &[String], rows: usize) -> &[String] {
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |at| at + 1);
    &lines[end.saturating_sub(rows)..end]
}

/// Whether Claude asks to confirm the switch to `model`, with Yes picked: Enter then does what the person chose.
pub fn asks_switch(tail: &str, model: &str) -> bool {
    let lines: Vec<&str> = tail
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let Some(at) = lines.iter().rposition(|line| *line == "Switch model?") else {
        return false;
    };
    let yes = lines[at..].windows(2).any(|pair| {
        pair[0]
            .strip_prefix('\u{276f}')
            .and_then(|line| line.trim().strip_prefix("1. Yes, switch to "))
            .is_some_and(|name| !model.is_empty() && name.contains(model))
            && pair[1] == "2. No, go back"
    });
    yes && lines
        .last()
        .is_some_and(|line| line.to_lowercase().starts_with("enter to confirm"))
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
