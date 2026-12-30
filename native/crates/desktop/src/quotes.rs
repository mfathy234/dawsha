//! Quotes a reply and its note as one message for a session.

use dawsha_core::ids::SessionId;

/// The maximum text accepted for one quoted reply or its comment.
pub const PART_MAX_CHARS: usize = 4_000;
/// The maximum size of the complete message.
pub const MESSAGE_MAX_CHARS: usize = 16_000;

/// A quote and its comment, scoped to the session that owns the reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteDraft {
    pub session: SessionId,
    pub quote: String,
    pub comment: String,
}

/// Makes a plain message whose quoted lines cannot read as the person's own words.
pub fn message(quote: &str, comment: &str) -> Result<String, &'static str> {
    let quote = quote.trim();
    let comment = comment.trim();
    if quote.is_empty() {
        return Err("Choose some reply text to quote.");
    }
    if quote.chars().count() > PART_MAX_CHARS || comment.chars().count() > PART_MAX_CHARS {
        return Err("That quote or comment is too long.");
    }
    let mut lines = vec!["Quoted reply:".to_owned()];
    lines.extend(quote.lines().map(|line| format!("> {line}")));
    if !comment.is_empty() {
        lines.push(String::new());
        lines.push(format!("Comment: {comment}"));
    }
    let body = lines.join("\n");
    if body.chars().count() > MESSAGE_MAX_CHARS {
        return Err("That message is too long.");
    }
    Ok(body)
}

/// Builds a quote only for its owning session.
pub fn for_session(draft: &QuoteDraft, session: SessionId) -> Result<String, &'static str> {
    if draft.session != session {
        return Err("That quote belongs to another session.");
    }
    message(&draft.quote, &draft.comment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_lines_are_marked_and_comment_follows() {
        assert_eq!(
            message("first\nsecond", "My note").expect("valid message"),
            "Quoted reply:\n> first\n> second\n\nComment: My note"
        );
    }

    #[test]
    fn long_or_empty_quotes_are_rejected() {
        assert!(message(" ", "note").is_err());
        assert!(message(&"x".repeat(PART_MAX_CHARS + 1), "").is_err());
    }
}
