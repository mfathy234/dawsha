//! Hides known secret values in text and JSON, as Dawsha 1's `maskSecrets` does: whole tokens of six characters or more,
//! in the spellings a server or an error can echo them in.

use serde_json::Value;

const MIN_LENGTH: usize = 6;
const MASK: &str = "\u{2022}\u{2022}\u{2022}\u{2022}";

/// The spellings of every secret, longest first.
pub struct Mask(Vec<String>);

impl Mask {
    /// Builds the masker for these secret values; short values are left alone.
    pub fn new(secrets: &[String]) -> Self {
        let mut found: Vec<String> = Vec::new();
        for secret in secrets.iter().filter(|s| s.chars().count() >= MIN_LENGTH) {
            let quoted = Value::String(secret.clone()).to_string();
            let encoded = [
                secret.clone(),
                quoted[1..quoted.len() - 1].to_string(),
                percent(secret, "-_.!~*'()"),
                percent(secret, "-_.!~*'();/?:@&=+$,#"),
                url::form_urlencoded::byte_serialize(secret.as_bytes()).collect(),
            ];
            for item in encoded {
                found.push(lower_percent(&item));
                found.push(item);
            }
        }
        found.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        found.dedup();
        Self(found)
    }

    /// The length in bytes of the longest spelling.
    pub fn longest(&self) -> usize {
        self.0.first().map_or(0, String::len)
    }

    /// The text with every whole secret replaced.
    pub fn text(&self, text: &str) -> String {
        let mut marks: Vec<(usize, usize)> = Vec::new();
        for secret in &self.0 {
            let first = secret.starts_with(|c: char| c.is_ascii_alphanumeric());
            let last = secret.ends_with(|c: char| c.is_ascii_alphanumeric());
            for (at, _) in text.match_indices(secret.as_str()) {
                let end = at + secret.len();
                let before = text[..at].chars().next_back();
                let after = text[end..].chars().next();
                let joined = first && before.is_some_and(|c| c.is_ascii_alphanumeric())
                    || last && after.is_some_and(|c| c.is_ascii_alphanumeric());
                if !joined {
                    marks.push((at, end));
                }
            }
        }
        if marks.is_empty() {
            return text.to_string();
        }
        marks.sort_unstable();
        let mut output = String::with_capacity(text.len());
        let mut done = 0;
        for (start, end) in marks {
            if start >= done {
                output.push_str(&text[done..start]);
                output.push_str(MASK);
                done = end;
            } else if end > done {
                done = end;
            }
        }
        output.push_str(&text[done..]);
        output
    }

    /// A copy of the JSON with every string value masked.
    pub fn value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.text(text)),
            Value::Array(items) => items.iter().map(|item| self.value(item)).collect(),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, item)| (key.clone(), self.value(item)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

fn percent(text: &str, keep: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || keep.as_bytes().contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn lower_percent(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut left = 0;
    for c in text.chars() {
        if c == '%' {
            left = 2;
            output.push(c);
        } else if left > 0 {
            left -= 1;
            output.push(c.to_ascii_lowercase());
        } else {
            output.push(c);
        }
    }
    output
}
