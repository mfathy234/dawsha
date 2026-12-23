//! Which prompt a phone is answering: every appearance gets its own fingerprint, so an answer that
//! arrives late never reaches a later prompt.

use crate::prompt_card::{edit_restriction, PromptCard, PromptKind};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// An answered prompt still on screen after this long is offered again.
const REOFFER_MS: u64 = 5_000;
/// The sentence for an answer that no longer matches what is on screen.
pub const CHANGED: &str =
    "That prompt changed or was already answered. Check the list and try again.";

#[derive(Debug)]
struct Tracked {
    text: String,
    sequence: u64,
    since: u64,
    answered_at: Option<u64>,
}

/// The prompts seen on screen, by session.
#[derive(Debug, Default)]
pub struct Tracker {
    sequence: u64,
    seen: HashMap<String, Tracked>,
}

/// The identity of one appearance of a prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Sixteen lowercase hexadecimal characters.
    pub fingerprint: String,
    /// When this appearance was first seen, in Unix milliseconds.
    pub since: u64,
}

impl Tracker {
    /// Takes in what a session's screen shows now. Returns None without a prompt, or while an
    /// answer to it is still taking effect.
    pub fn observe(&mut self, id: &str, card: Option<&PromptCard>, now: u64) -> Option<Offer> {
        let Some(card) = card else {
            self.seen.remove(id);
            return None;
        };
        let fresh = self.seen.get(id).is_none_or(|tracked| {
            tracked.text != card.text
                || tracked
                    .answered_at
                    .is_some_and(|at| now.saturating_sub(at) >= REOFFER_MS)
        });
        if fresh {
            self.sequence = self.sequence.wrapping_add(1);
            let tracked = Tracked {
                text: card.text.clone(),
                sequence: self.sequence,
                since: now,
                answered_at: None,
            };
            self.seen.insert(id.to_owned(), tracked);
        }
        let tracked = self.seen.get(id)?;
        if tracked.answered_at.is_some() {
            return None;
        }
        let digest = Sha256::digest(format!("{}:{}", tracked.sequence, tracked.text));
        Some(Offer {
            fingerprint: digest.iter().take(8).map(|b| format!("{b:02x}")).collect(),
            since: tracked.since,
        })
    }

    /// Marks the current appearance as answered.
    pub fn answered(&mut self, id: &str, now: u64) {
        if let Some(tracked) = self.seen.get_mut(id) {
            tracked.answered_at = Some(now);
        }
    }

    /// Checks an answer against the screen as it is now and takes the prompt, so that a second
    /// answer to it is refused. `allow` carries the project folder and the config-edit setting
    /// when the answer allows; a prompt the phone may not allow is refused and stays.
    pub fn take(
        &mut self,
        id: &str,
        card: Option<&PromptCard>,
        fingerprint: &str,
        allow: Option<(Option<&str>, bool)>,
        now: u64,
    ) -> Result<(), String> {
        let offer = self.observe(id, card, now);
        let (Some(card), Some(offer)) = (card, offer) else {
            return Err(CHANGED.to_owned());
        };
        if offer.fingerprint != fingerprint {
            return Err(CHANGED.to_owned());
        }
        if let Some((folder, allow_config_edits)) = allow {
            if let Some(block) = allow_block(card, folder, allow_config_edits) {
                return Err(block_message(block).to_owned());
            }
        }
        self.answered(id, now);
        Ok(())
    }
}

/// Why the phone may only deny this prompt, or None when it may allow it.
pub fn allow_block(
    card: &PromptCard,
    folder: Option<&str>,
    allow_config_edits: bool,
) -> Option<&'static str> {
    if card.truncated {
        Some("truncated")
    } else if card.kind == PromptKind::Other {
        Some("kind")
    } else if !card.allow_once {
        Some("selection")
    } else if allow_config_edits {
        None
    } else {
        edit_restriction(card, folder)
    }
}

/// The sentence for a refused Allow.
pub fn block_message(block: &str) -> &'static str {
    match block {
        "config" | "outside-project" => {
            "This edit touches files outside the project or CI and config files. Open Dawsha to allow it."
        }
        "truncated" => "Too long to show here. Open Dawsha to allow it.",
        _ => "Answer this one on the computer.",
    }
}

/// One line of plain text for the agent, without a leading slash command or shell marker.
pub fn deny_reason(value: &str) -> String {
    let plain = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>();
    let words = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let start = words.trim_start_matches([' ', '/', '!', '#', '@']);
    start
        .chars()
        .take(280)
        .collect::<String>()
        .trim()
        .to_owned()
}
