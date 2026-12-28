//! Home's "Needs you" widget: the sessions waiting for the user, what each one asks and the quick replies the window offers.
//! A reply is typed into the session's pane only after the user clicks it; this module only says what each reply sends.

use crate::pane::Kind;
use dawsha_status::prompt::{
    asks_permission, enter_allows_once, one_line, parse_menu_prompt, permission_prompt_text,
    whole_command,
};

/// The sentence shown while a waiting session shows no question the window can read.
pub const WAITING_TEXT: &str = "Waiting for your permission";
/// The most numbered choices a waiting session offers as quick replies.
pub const CHOICES_MAX: u32 = 9;

/// One quick reply: Allow and Deny answer a permission prompt; a number picks a menu row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickReply {
    Allow,
    Deny,
    Choice { number: u32, label: String },
}

impl QuickReply {
    /// The button's words: "Allow", "Deny" or "1. Yes", the way the Dawsha 1 Home numbers a choice.
    pub fn label(&self) -> String {
        match self {
            Self::Allow => "Allow".to_string(),
            Self::Deny => "Deny".to_string(),
            Self::Choice { number, label } => format!("{number}. {label}"),
        }
    }

    /// The bytes typed into the pane: Enter for Allow, Escape for Deny, the digit for a menu row.
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Self::Allow => b"\r".to_vec(),
            Self::Deny => b"\x1b".to_vec(),
            Self::Choice { number, .. } => number.to_string().into_bytes(),
        }
    }
}

/// A session that waits: its pane, its name, its kind, the question it shows and the quick replies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedsItem {
    pub pane: usize,
    pub title: String,
    pub kind: Kind,
    pub prompt: String,
    pub replies: Vec<QuickReply>,
}

/// A pane as the needs list reads it: whether it waits and the screen text at its bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedsRow {
    pub pane: usize,
    pub title: String,
    pub kind: Kind,
    pub waiting: bool,
    pub tail: String,
}

/// The line above a permission question, or the menu's question, or the waiting sentence when neither is readable.
pub fn prompt_line(tail: &str) -> String {
    let permission = permission_prompt_text(tail);
    if !permission.is_empty() {
        return permission;
    }
    parse_menu_prompt(tail)
        .map(|menu| menu.question)
        .filter(|question| !question.trim().is_empty())
        .unwrap_or_else(|| WAITING_TEXT.to_string())
}

/// The longest question a sidebar row carries.
const ASK_MAX: usize = 80;

/// What a waiting session asks, in a few words ("Run npm test?"), or `None` when its screen shows
/// no question.
pub fn needs_ask(tail: &str) -> Option<String> {
    ask_within(tail, ASK_MAX)
}

/// The longest question a card with an Allow button carries.
const CARD_ASK_MAX: usize = 240;

/// What a waiting session asks, for a card that can answer it: the command or file itself, never only its description.
pub fn card_ask(tail: &str) -> String {
    ask_within(tail, CARD_ASK_MAX).unwrap_or_else(|| prompt_line(tail))
}

/// Whether a card shows all of the command that Allow would run, and Allow runs it only this once. When either cannot
/// be told, the card offers no Allow.
pub fn shows_all(tail: &str) -> bool {
    enter_allows_once(tail) && whole_command(tail).is_some_and(|command| fits_card(&command))
}

/// Whether the command fits on a card whole.
pub fn fits_card(command: &str) -> bool {
    // "Run " and "?" stand around the command.
    one_line(command).chars().count() + 5 <= CARD_ASK_MAX
}

fn ask_within(tail: &str, most: usize) -> Option<String> {
    // The command Allow would run is the one shown, whenever the screen proves it whole.
    let (tool, target) = match whole_command(tail) {
        Some(command) => ("Bash".to_string(), command),
        None => {
            let detail = dawsha_status::prompt::parse_permission_detail(tail);
            (detail.tool, detail.target)
        }
    };
    let target = one_line(&target);
    let verb = match tool.as_str() {
        "Bash" => Some("Run"),
        "Edit" => Some("Edit"),
        "Write" => Some("Write"),
        "Read" => Some("Read"),
        "WebFetch" => Some("Fetch"),
        _ => None,
    };
    let text = match verb.filter(|_| !target.is_empty()) {
        Some(verb) => format!("{verb} {target}?"),
        None => Some(prompt_line(tail))
            .filter(|line| line != WAITING_TEXT)?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    };
    if text.is_empty() {
        return None;
    }
    Some(if text.chars().count() > most {
        let head: String = text.chars().take(most - 1).collect();
        format!("{head}…")
    } else {
        text
    })
}

/// The quick replies a waiting screen offers: Allow and Deny for a permission question, the numbered rows for a menu,
/// and none when the screen shows neither. A permission question never offers its numbered rows, and only Deny when
/// the card cannot show everything Allow would run.
pub fn quick_replies(tail: &str) -> Vec<QuickReply> {
    if asks_permission(tail) {
        if !shows_all(tail) {
            return vec![QuickReply::Deny];
        }
        return vec![QuickReply::Allow, QuickReply::Deny];
    }
    parse_menu_prompt(tail).map_or_else(Vec::new, |menu| {
        menu.options
            .into_iter()
            .filter(|option| option.number <= CHOICES_MAX)
            .map(|option| QuickReply::Choice {
                number: option.number,
                label: option.label,
            })
            .collect()
    })
}

/// The waiting sessions, in pane order.
pub fn needs_items(rows: &[NeedsRow]) -> Vec<NeedsItem> {
    rows.iter()
        .filter(|row| row.waiting)
        .map(|row| NeedsItem {
            pane: row.pane,
            title: row.title.clone(),
            kind: row.kind,
            prompt: card_ask(&row.tail),
            replies: quick_replies(&row.tail),
        })
        .collect()
}
