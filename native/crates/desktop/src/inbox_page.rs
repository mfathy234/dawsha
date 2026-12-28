//! The Inbox's view-model: which sessions it lists, what one is asking and whether an answer may still be typed into it.

use crate::home_needs::{card_ask, quick_replies, QuickReply, CHOICES_MAX};
use dawsha_status::prompt::{asks_permission, parse_menu_prompt};

pub const EMPTY: &str = "Nothing needs you.";

/// What a waiting screen asks and the ways to answer it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    pub replies: Vec<QuickReply>,
    /// The screen the question was read from; an answer is only good while the screen still shows it.
    pub screen: String,
}

/// Reads the question from the bottom of a screen. A numbered menu offers its rows; a permission question offers only
/// what [`quick_replies`] does, never its rows.
pub fn question(tail: &str) -> Question {
    let menu: Vec<QuickReply> = parse_menu_prompt(tail).map_or_else(Vec::new, |menu| {
        menu.options
            .into_iter()
            .filter(|option| option.number <= CHOICES_MAX)
            .map(|option| QuickReply::Choice {
                number: option.number,
                label: option.label,
            })
            .collect()
    });
    Question {
        text: card_ask(tail),
        replies: if menu.is_empty() || asks_permission(tail) {
            quick_replies(tail)
        } else {
            menu
        },
        screen: tail
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n")
            .trim_end()
            .to_string(),
    }
}

/// The reply a number key picks: that numbered row, else 1 allows and 2 denies, whether or not Allow is offered.
pub fn choice(question: &Question, number: u32) -> Option<QuickReply> {
    question
        .replies
        .iter()
        .find(|reply| match reply {
            QuickReply::Choice { number: found, .. } => *found == number,
            QuickReply::Allow => number == 1,
            QuickReply::Deny => number == 2,
        })
        .cloned()
}

/// One session in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub session: u64,
    pub needs: bool,
    /// How long it has waited or been done, in seconds.
    pub secs: u64,
}

/// The waiting sessions first, longest first; then the unseen ones, newest first.
pub fn order(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.sort_by_key(|entry| {
        let age = if entry.needs {
            u64::MAX - entry.secs
        } else {
            entry.secs
        };
        (!entry.needs, age)
    });
    entries
}

/// "2 need you · 1 unread".
pub fn summary(entries: &[Entry]) -> String {
    let needs = entries.iter().filter(|e| e.needs).count();
    let unread = entries.len() - needs;
    let mut parts = Vec::new();
    if needs > 0 {
        let verb = if needs == 1 { "needs" } else { "need" };
        parts.push(format!("{needs} {verb} you"));
    }
    if unread > 0 {
        parts.push(format!("{unread} unread"));
    }
    parts.join(" · ")
}

/// "Needs you · 4m" or "Done · 12m"; without the time under a minute.
pub fn wait(needs: bool, secs: u64) -> String {
    let word = if needs { "Needs you" } else { "Done" };
    let age = match secs {
        0..=59 => return word.to_string(),
        60..=3599 => format!("{}m", secs / 60),
        3600..=172_799 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    };
    format!("{word} · {age}")
}

/// The session `delta` rows from `current`, staying inside the list.
pub fn step(entries: &[Entry], current: Option<u64>, delta: isize) -> Option<u64> {
    let at = entries
        .iter()
        .position(|e| Some(e.session) == current)
        .unwrap_or(0);
    let next = at
        .saturating_add_signed(delta)
        .min(entries.len().checked_sub(1)?);
    entries.get(next).map(|e| e.session)
}

/// The row to select once `removed` leaves the list: the one after it, else the one before.
pub fn after(entries: &[Entry], removed: u64) -> Option<u64> {
    let at = entries.iter().position(|e| e.session == removed)?;
    entries
        .get(at + 1)
        .or_else(|| at.checked_sub(1).and_then(|before| entries.get(before)))
        .map(|e| e.session)
}
