//! Document text helpers: LSP content changes applied the way a server applies them, and the URI forms servers use.

use crate::types::{ContentChange, Position};
use std::path::Path;

/// Byte offsets where each line starts; CRLF, CR and LF all end a line.
fn line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' => {
                if bytes.get(index + 1) == Some(&b'\n') {
                    index += 1;
                }
                starts.push(index + 1);
            }
            b'\n' => starts.push(index + 1),
            _ => {}
        }
        index += 1;
    }
    starts
}

/// The byte offset of an LSP position. Characters count UTF-16 units, and a character past the line ends at the line's end.
fn offset_at(text: &str, starts: &[usize], position: Position) -> usize {
    if position.line >= starts.len() {
        return text.len();
    }
    let start = starts[position.line];
    let end = starts.get(position.line + 1).copied().unwrap_or(text.len());
    let mut offset = start;
    let mut units = 0;
    for ch in text[start..end].chars() {
        if units >= position.character {
            break;
        }
        units += ch.len_utf16();
        offset += ch.len_utf8();
    }
    offset.min(end)
}

/// Applies content changes in order. A change without a range replaces the whole text.
pub fn apply_content_changes(text: &str, changes: &[ContentChange]) -> String {
    let mut current = text.to_string();
    for change in changes {
        let Some(range) = change.range else {
            current = change.text.clone();
            continue;
        };
        let starts = line_starts(&current);
        let from = offset_at(&current, &starts, range.start);
        let to = offset_at(&current, &starts, range.end);
        let mut next = String::with_capacity(current.len() + change.text.len());
        next.push_str(&current[..from]);
        next.push_str(&change.text);
        next.push_str(&current[from.max(to)..]);
        current = next;
    }
    current
}

/// Servers write the same file URI in different ways (`c:` or `C:`, `%3A` or `:`); documents are looked up by this form.
pub fn normalize_uri(uri: &str) -> String {
    const PREFIX: &str = "file:///";
    let Some(head) = uri.get(..PREFIX.len()) else {
        return uri.to_string();
    };
    if !head.eq_ignore_ascii_case(PREFIX) {
        return uri.to_string();
    }
    let rest = &uri[PREFIX.len()..];
    let bytes = rest.as_bytes();
    let drive = match bytes {
        [letter, b':', ..] if letter.is_ascii_alphabetic() => Some((*letter, 2)),
        [letter, b'%', b'3', b'A' | b'a', ..] if letter.is_ascii_alphabetic() => Some((*letter, 4)),
        _ => None,
    };
    match drive {
        Some((letter, width)) => format!(
            "{PREFIX}{}:{}",
            (letter as char).to_ascii_lowercase(),
            &rest[width..]
        ),
        None => uri.to_string(),
    }
}

/// The JavaScript `encodeURIComponent` of one path segment.
pub fn encode_component(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The `file:` URI of a workspace folder, as the server's `rootUri` expects it.
pub fn root_uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let trimmed = text.trim_start_matches('/');
    let encoded = trimmed
        .split('/')
        .map(encode_component)
        .collect::<Vec<_>>()
        .join("/");
    let bytes = encoded.as_bytes();
    let encoded = match bytes {
        [letter, b'%', b'3', b'A', ..] if letter.is_ascii_alphabetic() => {
            format!("{}:{}", *letter as char, &encoded[4..])
        }
        _ => encoded,
    };
    format!("file:///{encoded}")
}

/// The path a `file:` URI names on this platform; None for anything that is not a local file URI.
pub fn file_path_from_uri(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    if !rest.starts_with('/') {
        return None;
    }
    let decoded = percent_decode(rest)?;
    let bytes = decoded.as_bytes();
    let path = match bytes {
        [b'/', letter, b':', ..] if letter.is_ascii_alphabetic() => decoded[1..].to_string(),
        _ => decoded,
    };
    Some(if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path
    })
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = bytes
                .get(index + 1)
                .and_then(|b| (*b as char).to_digit(16))?;
            let low = bytes
                .get(index + 2)
                .and_then(|b| (*b as char).to_digit(16))?;
            out.push((high * 16 + low) as u8);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}
