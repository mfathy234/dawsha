//! Finds the first syntax error of a JSON text, with the released app's words and position.

use crate::json::JsonError;

/// Nesting beyond this is not searched; the parser's own message is used instead.
const MAX_DEPTH: usize = 200;

struct Scan<'a> {
    chars: &'a [char],
    at: usize,
}

type Step = Result<(), Option<String>>;

impl Scan<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn skip(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.at += 1;
        }
    }

    fn fail(&self, expected: &str) -> Step {
        Err(Some(match self.peek() {
            Some(found) => format!("Found \"{found}\" where {expected} should be."),
            None => format!("The text ends where {expected} should be."),
        }))
    }

    fn string(&mut self) -> Step {
        self.at += 1;
        loop {
            match self.peek() {
                None => return Err(Some("The string is never closed.".into())),
                Some('"') => {
                    self.at += 1;
                    return Ok(());
                }
                Some(c) if c < ' ' => {
                    return Err(Some(
                        "A string cannot contain a raw line break or control character.".into(),
                    ))
                }
                Some('\\') => self.escape()?,
                Some(_) => self.at += 1,
            }
        }
    }

    fn escape(&mut self) -> Step {
        match self.chars.get(self.at + 1) {
            Some('u') => {
                let hex = self.chars.get(self.at + 2..self.at + 6);
                if !hex.is_some_and(|four| four.iter().all(char::is_ascii_hexdigit)) {
                    return Err(Some("A \\u escape needs four hex digits.".into()));
                }
                self.at += 6;
            }
            Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => self.at += 2,
            _ => return Err(Some("This escape sequence is not valid.".into())),
        }
        Ok(())
    }

    fn value(&mut self, depth: usize) -> Step {
        if depth > MAX_DEPTH {
            return Err(None);
        }
        self.skip();
        match self.peek() {
            Some('{') => self.object(depth),
            Some('[') => self.array(depth),
            Some('"') => self.string(),
            _ => self.scalar(),
        }
    }

    fn object(&mut self, depth: usize) -> Step {
        self.at += 1;
        self.skip();
        if self.peek() == Some('}') {
            self.at += 1;
            return Ok(());
        }
        loop {
            self.skip();
            if self.peek() != Some('"') {
                return self.fail("a property name in double quotes");
            }
            self.string()?;
            self.skip();
            if self.peek() != Some(':') {
                return self.fail("a colon");
            }
            self.at += 1;
            self.value(depth + 1)?;
            self.skip();
            match self.peek() {
                Some(',') => self.at += 1,
                Some('}') => {
                    self.at += 1;
                    return Ok(());
                }
                _ => return self.fail("a comma or '}'"),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Step {
        self.at += 1;
        self.skip();
        if self.peek() == Some(']') {
            self.at += 1;
            return Ok(());
        }
        loop {
            self.value(depth + 1)?;
            self.skip();
            match self.peek() {
                Some(',') => self.at += 1,
                Some(']') => {
                    self.at += 1;
                    return Ok(());
                }
                _ => return self.fail("a comma or ']'"),
            }
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        self.at - start
    }

    fn scalar(&mut self) -> Step {
        for word in ["true", "false", "null"] {
            if word
                .chars()
                .enumerate()
                .all(|(i, c)| self.chars.get(self.at + i) == Some(&c))
            {
                self.at += word.len();
                return Ok(());
            }
        }
        let start = self.at;
        if self.peek() == Some('-') {
            self.at += 1;
        }
        if self.peek() == Some('0') {
            self.at += 1;
        } else if self.digits() == 0 {
            self.at = start;
            return self.fail("a value");
        }
        for marks in [&['.'][..], &['e', 'E'][..]] {
            let mark = self.at;
            if self.peek().is_some_and(|c| marks.contains(&c)) {
                self.at += 1;
                if marks.len() > 1 && matches!(self.peek(), Some('+' | '-')) {
                    self.at += 1;
                }
                if self.digits() == 0 {
                    self.at = mark;
                }
            }
        }
        Ok(())
    }
}

/// The first syntax error in `text`, or `None` when this reader finds none.
pub(crate) fn locate(text: &str) -> Option<JsonError> {
    let chars: Vec<char> = text.chars().collect();
    let mut scan = Scan {
        chars: &chars,
        at: 0,
    };
    let outcome = scan.value(0).and_then(|()| {
        scan.skip();
        if scan.at < chars.len() {
            scan.fail("the end of the document")
        } else {
            Ok(())
        }
    });
    let message = outcome.err().flatten()?;
    let before = chars.get(..scan.at.min(chars.len()))?;
    let line = before.iter().filter(|c| **c == '\n').count() + 1;
    let column = before.iter().rev().take_while(|c| **c != '\n').count() + 1;
    Some(JsonError {
        message,
        line,
        column,
    })
}
