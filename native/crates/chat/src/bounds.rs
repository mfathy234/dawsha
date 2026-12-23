//! Cuts very long messages, so one of them cannot slow every frame of the thread.

use crate::Turn;

/// The most of one message the thread keeps.
pub const MESSAGE_CHARS_MAX: usize = 24_000;

/// Shortens each long message and marks it, so the thread can say so.
pub fn shorten(turns: &mut [Turn]) {
    let messages = turns
        .iter_mut()
        .filter(|turn| turn.role == "user" || turn.role == "assistant");
    for turn in messages {
        if let Some((end, _)) = turn.text.char_indices().nth(MESSAGE_CHARS_MAX) {
            turn.text.truncate(end);
            turn.text.truncate(turn.text.trim_end().len());
            turn.text.push_str("\n…");
            turn.truncated = true;
        }
    }
}
