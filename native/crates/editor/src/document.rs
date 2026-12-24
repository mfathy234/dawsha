//! Decodes a file's bytes into editor text and encodes it back: UTF-8 with or without a BOM, UTF-16 with a BOM, and the line ending as found.

/// How the bytes of a file are encoded on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

/// The line break a file uses. The buffer always holds `\n`; this is what a save writes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
    Cr,
}

impl LineEnding {
    /// The characters this line ending writes.
    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::Crlf => "\r\n",
            LineEnding::Cr => "\r",
        }
    }
}

/// Why a file cannot be opened as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadError {
    /// The file has NUL bytes, so it is treated as binary.
    Binary,
    /// The bytes are not valid in the encoding the file claims.
    NotText,
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Binary => write!(
                f,
                "This file looks like binary data, so it cannot be edited as text."
            ),
            LoadError::NotText => write!(
                f,
                "This file is not valid text in its encoding, so it was not opened."
            ),
        }
    }
}

impl std::error::Error for LoadError {}

/// A decoded file: its text with every line break as `\n`, and what the file used on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub text: String,
    pub encoding: Encoding,
    pub line_ending: LineEnding,
    /// The ending after each line break in `text`.
    pub line_endings: Vec<LineEnding>,
    /// True when the file contains more than one kind of line ending.
    pub mixed_line_endings: bool,
}

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Decodes the bytes of a file. Text with NUL bytes is binary; UTF-8 is strict, so bad bytes are refused rather than replaced.
pub fn decode(bytes: &[u8]) -> Result<Document, LoadError> {
    let (encoding, text) = if bytes.starts_with(&[0xFF, 0xFE]) {
        (
            Encoding::Utf16Le,
            decode_utf16(&bytes[2..], u16::from_le_bytes)?,
        )
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        (
            Encoding::Utf16Be,
            decode_utf16(&bytes[2..], u16::from_be_bytes)?,
        )
    } else {
        if bytes.contains(&0) {
            return Err(LoadError::Binary);
        }
        let (encoding, body) = match bytes.strip_prefix(UTF8_BOM) {
            Some(rest) => (Encoding::Utf8Bom, rest),
            None => (Encoding::Utf8, bytes),
        };
        let text = std::str::from_utf8(body).map_err(|_| LoadError::NotText)?;
        (encoding, text.to_string())
    };
    let (text, line_ending, mixed_line_endings, line_endings) = normalise_breaks(&text);
    Ok(Document {
        text,
        encoding,
        line_ending,
        line_endings,
        mixed_line_endings,
    })
}

fn decode_utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> Result<String, LoadError> {
    if !bytes.len().is_multiple_of(2) {
        return Err(LoadError::NotText);
    }
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs.iter().map(|pair| read(*pair)).collect();
    String::from_utf16(&units).map_err(|_| LoadError::NotText)
}

/// Replaces `\r\n` and lone `\r` with `\n`, reporting the first break found and whether the breaks differ.
fn normalise_breaks(text: &str) -> (String, LineEnding, bool, Vec<LineEnding>) {
    let mut out = String::with_capacity(text.len());
    let mut first: Option<LineEnding> = None;
    let mut mixed = false;
    let mut endings = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let ending = match ch {
            '\n' => LineEnding::Lf,
            '\r' if chars.peek() == Some(&'\n') => {
                chars.next();
                LineEnding::Crlf
            }
            '\r' => LineEnding::Cr,
            other => {
                out.push(other);
                continue;
            }
        };
        match first {
            None => first = Some(ending),
            Some(seen) if seen != ending => mixed = true,
            Some(_) => {}
        }
        out.push('\n');
        endings.push(ending);
    }
    (out, first.unwrap_or(LineEnding::Lf), mixed, endings)
}

/// Encodes editor text for disk: every `\n` becomes the line ending and the BOM the encoding needs is written first.
pub fn encode(text: &str, encoding: Encoding, line_ending: LineEnding) -> Vec<u8> {
    let body = if line_ending == LineEnding::Lf {
        text.to_string()
    } else {
        text.replace('\n', line_ending.as_str())
    };
    match encoding {
        Encoding::Utf8 => body.into_bytes(),
        Encoding::Utf8Bom => [UTF8_BOM, body.as_bytes()].concat(),
        Encoding::Utf16Le => encode_utf16(&body, &[0xFF, 0xFE], u16::to_le_bytes),
        Encoding::Utf16Be => encode_utf16(&body, &[0xFE, 0xFF], u16::to_be_bytes),
    }
}

/// Encodes text while preserving each supplied line ending; missing entries use `fallback`.
pub fn encode_with_endings(
    text: &str,
    encoding: Encoding,
    endings: &[LineEnding],
    fallback: LineEnding,
) -> Vec<u8> {
    let mut body = String::with_capacity(text.len());
    let mut line = 0;
    for ch in text.chars() {
        if ch == '\n' {
            body.push_str(endings.get(line).copied().unwrap_or(fallback).as_str());
            line += 1;
        } else {
            body.push(ch);
        }
    }
    match encoding {
        Encoding::Utf8 => body.into_bytes(),
        Encoding::Utf8Bom => [UTF8_BOM, body.as_bytes()].concat(),
        Encoding::Utf16Le => encode_utf16(&body, &[0xFF, 0xFE], u16::to_le_bytes),
        Encoding::Utf16Be => encode_utf16(&body, &[0xFE, 0xFF], u16::to_be_bytes),
    }
}

fn encode_utf16(text: &str, bom: &[u8], write: fn(u16) -> [u8; 2]) -> Vec<u8> {
    let mut out = bom.to_vec();
    for unit in text.encode_utf16() {
        out.extend_from_slice(&write(unit));
    }
    out
}
