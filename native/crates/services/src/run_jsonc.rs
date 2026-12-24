//! Parses JSON with comments and trailing commas (JSONC) without evaluating anything, leaving quoted text untouched.

use serde_json::Value;

fn next_is_closer(chars: &[char], from: usize) -> bool {
    chars[from..]
        .iter()
        .find(|c| !c.is_whitespace())
        .is_some_and(|c| *c == '}' || *c == ']')
}

fn strip_comments(text: &[char]) -> Vec<char> {
    let mut clean = Vec::with_capacity(text.len());
    let mut quoted = false;
    let mut escape = false;
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        let next = text.get(i + 1).copied();
        if quoted {
            clean.push(c);
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                quoted = false;
            }
        } else if c == '"' {
            quoted = true;
            clean.push(c);
        } else if c == '/' && next == Some('/') {
            while i < text.len() && text[i] != '\n' {
                i += 1;
            }
            clean.push('\n');
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i < text.len() && !(text[i] == '*' && text.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 1;
        } else {
            clean.push(c);
        }
        i += 1;
    }
    clean
}

fn strip_trailing_commas(clean: &[char]) -> String {
    let mut result = String::with_capacity(clean.len());
    let mut quoted = false;
    let mut escape = false;
    for (i, &c) in clean.iter().enumerate() {
        if quoted {
            result.push(c);
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                quoted = false;
            }
            continue;
        }
        if c == '"' {
            quoted = true;
        }
        if c == ',' && next_is_closer(clean, i + 1) {
            continue;
        }
        result.push(c);
    }
    result
}

/// Parses a JSON document that may contain `//` and `/* */` comments and trailing commas.
pub fn parse_run_json(text: &str) -> Result<Value, serde_json::Error> {
    let chars: Vec<char> = text.chars().collect();
    serde_json::from_str(&strip_trailing_commas(&strip_comments(&chars)))
}
