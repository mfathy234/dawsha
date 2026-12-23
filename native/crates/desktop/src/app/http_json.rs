//! Splits one line of indented JSON into the pieces the screen colours.

/// What a piece of a JSON line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    /// Punctuation, spaces and plain text.
    Plain,
    /// An object key.
    Key,
    /// A string value.
    Text,
    /// A number.
    Number,
    /// `true`, `false` or `null`.
    Word,
}

/// One coloured run of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// The characters.
    pub text: String,
    /// How they are coloured.
    pub token: Token,
}

impl Piece {
    /// An uncoloured piece.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            token: Token::Plain,
        }
    }
}

/// The pieces of one line.
pub fn json_line(line: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut plain = String::new();
    let mut rest = line;
    while let Some(first) = rest.chars().next() {
        let (length, token) = if first == '"' {
            let length = string_length(rest);
            let key = rest
                .get(length..)
                .is_some_and(|after| after.trim_start().starts_with(':'));
            (length, if key { Token::Key } else { Token::Text })
        } else if first == '-' || first.is_ascii_digit() {
            let length = rest
                .find(|c: char| !(c.is_ascii_digit() || "-+.eE".contains(c)))
                .unwrap_or(rest.len());
            (length, Token::Number)
        } else if let Some(word) = ["true", "false", "null"]
            .iter()
            .find(|word| rest.starts_with(**word))
        {
            (word.len(), Token::Word)
        } else {
            (first.len_utf8(), Token::Plain)
        };
        let (head, tail) = rest.split_at(length.min(rest.len()));
        if token == Token::Plain {
            plain.push_str(head);
        } else {
            if !plain.is_empty() {
                pieces.push(Piece::plain(std::mem::take(&mut plain)));
            }
            pieces.push(Piece {
                text: head.to_owned(),
                token,
            });
        }
        rest = tail;
    }
    if !plain.is_empty() {
        pieces.push(Piece::plain(plain));
    }
    pieces
}

fn string_length(text: &str) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        if c == '"' && !escaped {
            return at + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    text.len()
}
