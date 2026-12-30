//! Quotes several replies and their notes as one message for a session.

use dawsha_core::ids::SessionId;

/// The maximum text accepted for one quoted reply or its comment.
pub const PART_MAX_CHARS: usize = 4_000;
/// The maximum size of the complete message.
pub const MESSAGE_MAX_CHARS: usize = 16_000;

/// One quoted reply and its note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteDraft {
    pub quote: String,
    pub comment: String,
}

/// The ordered quote list belonging to one session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteList {
    pub session: SessionId,
    pub items: Vec<QuoteDraft>,
}

impl QuoteList {
    pub fn new(session: SessionId) -> Self {
        Self {
            session,
            items: Vec::new(),
        }
    }

    pub fn add(&mut self, quote: impl Into<String>) {
        self.items.push(QuoteDraft {
            quote: quote.into(),
            comment: String::new(),
        });
    }

    pub fn comment(&mut self, index: usize, comment: impl Into<String>) -> bool {
        let Some(item) = self.items.get_mut(index) else {
            return false;
        };
        item.comment = comment.into();
        true
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.items.remove(index);
        true
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// Makes a plain message with every quoted line marked as quoted.
pub fn message(quotes: &[QuoteDraft]) -> Result<String, &'static str> {
    if quotes.is_empty() {
        return Err("Choose some reply text to quote.");
    }
    let mut lines = Vec::new();
    for item in quotes {
        let quote = item.quote.trim();
        let comment = split_lines(item.comment.trim())
            .collect::<Vec<_>>()
            .join("\n");
        if quote.trim().is_empty() {
            return Err("Choose some reply text to quote.");
        }
        let quote_lines = split_lines(quote).collect::<Vec<_>>();
        let quote = quote_lines.join("\n");
        if quote.chars().count() > PART_MAX_CHARS || comment.chars().count() > PART_MAX_CHARS {
            return Err("That quote or comment is too long.");
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push("Quoted reply:".to_owned());
        lines.extend(quote_lines.iter().map(|line| format!("> {line}")));
        if !comment.trim().is_empty() {
            lines.push(String::new());
            let mut comment_lines = comment.lines();
            if let Some(first) = comment_lines.next() {
                lines.push(format!("Comment: {first}"));
                lines.extend(comment_lines.map(str::to_owned));
            }
        }
    }
    let body = lines.join("\n");
    if body.chars().count() > MESSAGE_MAX_CHARS {
        return Err("That message is too long.");
    }
    Ok(body)
}

fn split_lines(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split([
        '\n', '\r', '\u{2028}', '\u{2029}', '\u{0085}', '\u{000b}', '\u{000c}',
    ])
    .map(clean)
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_all_line_breaks_and_keeps_blank_lines_marked() {
        let quote = "a\r\rb\u{2028}c\u{2029}d\u{0085}e\u{000b}f\u{000c}\u{0001}g";
        let result = message(&[QuoteDraft {
            quote: quote.into(),
            comment: "note\u{0007} here".into(),
        }])
        .expect("message");
        assert_eq!(
            result,
            "Quoted reply:\n> a\n> \n> b\n> c\n> d\n> e\n> f\n> g\n\nComment: note here"
        );
    }

    #[test]
    fn keeps_order_and_uses_total_limit() {
        let quotes = [
            QuoteDraft {
                quote: "first".into(),
                comment: "one".into(),
            },
            QuoteDraft {
                quote: "second".into(),
                comment: "two".into(),
            },
        ];
        let body = message(&quotes).expect("message");
        assert!(body.find("first").expect("first") < body.find("second").expect("second"));
        assert!(message(&vec![
            QuoteDraft {
                quote: "x".repeat(PART_MAX_CHARS),
                comment: String::new()
            };
            5
        ])
        .is_err());
    }

    #[test]
    fn keeps_comment_line_breaks_after_cleaning() {
        let result = message(&[QuoteDraft {
            quote: "first\nsecond".into(),
            comment: "one\u{0007}\ntwo".into(),
        }])
        .expect("message");
        assert_eq!(
            result,
            "Quoted reply:\n> first\n> second\n\nComment: one\ntwo"
        );
    }

    #[test]
    fn list_adds_changes_removes_and_clears() {
        let mut list = QuoteList::new(SessionId(4));
        list.add("reply");
        assert!(list.comment(0, "note"));
        assert_eq!(list.items[0].comment, "note");
        assert!(list.remove(0));
        list.add("again");
        list.clear();
        assert!(list.items.is_empty());
    }
}
