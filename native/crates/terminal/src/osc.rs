//! Incremental, bounded parsing of terminal OSC events that the window can act on.

use dawsha_core::local_path::is_local;
use std::path::Path;

const OSC_MAX_BYTES: usize = 12_000;

/// A shell or terminal event carried by an OSC sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OscEvent {
    /// Taskbar progress from OSC 9;4;state;percent.
    Progress { state: u8, percent: u8 },
    /// A command ended; metadata is emitted by the shell integration, never inferred from input.
    CommandFinished {
        exit_code: i32,
        duration_ms: u64,
        command: String,
        folder: String,
    },
    /// The shell changed its working directory with OSC 7.
    Directory(String),
}

/// Incrementally parses OSC data without retaining a sequence larger than 12,000 bytes.
#[derive(Default)]
pub struct OscParser {
    data: Option<Vec<u8>>,
    escape: bool,
    secret: Option<String>,
}

impl std::fmt::Debug for OscParser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OscParser")
            .field("data", &self.data.as_ref().map(|_| "[redacted]"))
            .field("escape", &self.escape)
            .field("secret", &"[redacted]")
            .finish()
    }
}

impl OscParser {
    /// Creates a parser that accepts command completion events authenticated by `secret`.
    pub fn with_secret(secret: &str) -> Self {
        Self {
            data: None,
            escape: false,
            secret: Some(secret.to_owned()),
        }
    }

    /// Feeds PTY bytes and returns the complete, valid events in them.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<OscEvent> {
        let mut events = Vec::new();
        for byte in bytes {
            if self.data.is_some() {
                if self.escape && *byte != b'\\' {
                    // Any other escape abandons the sequence and may start the next one.
                    self.data = None;
                } else {
                    self.data_byte(*byte, &mut events);
                    continue;
                }
            }
            if self.escape && *byte == b']' {
                self.data = Some(Vec::new());
            }
            self.escape = *byte == 0x1b;
        }
        events
    }

    fn data_byte(&mut self, byte: u8, events: &mut Vec<OscEvent>) {
        if byte == 0x07 || self.escape {
            if let Some(data) = self.data.take() {
                events.extend(parse_event(&data, self.secret.as_deref()));
            }
            self.escape = false;
        } else if byte == 0x1b {
            self.escape = true;
        } else if byte == 0x18 || byte == 0x1a {
            self.data = None;
        } else if let Some(data) = self.data.as_mut() {
            data.push(byte);
            if data.len() > OSC_MAX_BYTES {
                self.data = None;
            }
        }
    }
}

fn parse_event(data: &[u8], secret: Option<&str>) -> Option<OscEvent> {
    let text = std::str::from_utf8(data).ok()?;
    if let Some(rest) = text.strip_prefix("9;4;") {
        let mut parts = rest.split(';');
        let state = parts.next()?.parse::<u8>().ok()?;
        let percent = parts
            .next()
            .map_or(Some(0), |part| part.parse::<u8>().ok())?;
        if parts.next().is_none() && state <= 4 && percent <= 100 {
            return Some(OscEvent::Progress { state, percent });
        }
        return None;
    }
    if let Some(rest) = text.strip_prefix("133;D;") {
        let mut parts = rest.split(';');
        let exit_code = parts.next()?.parse::<i32>().ok()?;
        let duration_ms = parts.next()?.parse::<u64>().ok()?;
        let command = decode_base64(parts.next()?)?;
        let folder = decode_base64(parts.next()?)?;
        let supplied_secret = parts.next()?;
        if secret == Some(supplied_secret)
            && parts.next().is_none()
            && !command.is_empty()
            && command.len() <= 4096
            && folder.len() <= 4096
        {
            return Some(OscEvent::CommandFinished {
                exit_code,
                duration_ms,
                command,
                folder,
            });
        }
        return None;
    }
    if let Some(uri) = text.strip_prefix("7;file://") {
        return decode_directory(uri).map(OscEvent::Directory);
    }
    None
}

const COMMAND_MARKER: &[u8] = b"\x1b]133;D";

/// Removes complete command completion OSC sequences, including their command text and secret.
pub fn strip_command_sequences(bytes: &[u8]) -> Vec<u8> {
    strip_command_sequences_pending(bytes).0
}

/// Removes command sequences and returns any unfinished one for the next PTY read. What is held never
/// grows past the parser's limit: a longer sequence is not one of ours and is let through.
pub fn strip_command_sequences_pending(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some((&first, tail)) = rest.split_first() {
        if first == 0x1b && rest.len() < COMMAND_MARKER.len() && COMMAND_MARKER.starts_with(rest) {
            return (out, rest.to_vec());
        }
        if rest.starts_with(COMMAND_MARKER) {
            match marker_end(rest) {
                MarkerEnd::At(end) => {
                    rest = rest.get(end..).unwrap_or_default();
                    continue;
                }
                MarkerEnd::Open => return (out, rest.to_vec()),
                MarkerEnd::TooLong => {}
            }
        }
        out.push(first);
        rest = tail;
    }
    (out, Vec::new())
}

/// What a recording still gets of the bytes held when a session exits: all of them, unless they are
/// an unfinished command sequence.
pub fn held_for_recording(held: Vec<u8>) -> Vec<u8> {
    if held.starts_with(COMMAND_MARKER) {
        Vec::new()
    } else {
        held
    }
}

enum MarkerEnd {
    At(usize),
    Open,
    TooLong,
}

/// Where the sequence at the start of `bytes` ends, by the same rules as [`OscParser::feed`].
fn marker_end(bytes: &[u8]) -> MarkerEnd {
    for (index, byte) in bytes.iter().enumerate().skip(2) {
        match byte {
            0x07 | 0x18 | 0x1a => return MarkerEnd::At(index + 1),
            0x1b => {
                return match bytes.get(index + 1) {
                    Some(b'\\') => MarkerEnd::At(index + 2),
                    Some(_) => MarkerEnd::At(index),
                    None => MarkerEnd::Open,
                }
            }
            _ if index - 1 > OSC_MAX_BYTES => return MarkerEnd::TooLong,
            _ => {}
        }
    }
    MarkerEnd::Open
}

/// The folder in a `file://` address. One on a network share or a device is dropped, judged after
/// decoding, because only looking at it would make Windows send the login proof to that host.
/// The local path a `file:` address names. Network shares and devices are refused after decoding.
pub fn file_path(address: &str) -> Option<String> {
    let scheme = address.get(..7)?;
    scheme
        .eq_ignore_ascii_case("file://")
        .then(|| decode_directory(&address[7..]))?
        // `file://server/share` leaves a relative name.
        .filter(|path| Path::new(path).is_absolute())
}

fn decode_directory(uri: &str) -> Option<String> {
    decode_any_directory(uri).filter(|path| {
        let bare = path.trim_start_matches(['/', '\\']);
        path.len() - bare.len() < 2 && is_local(Path::new(path))
    })
}

fn decode_any_directory(uri: &str) -> Option<String> {
    let path = uri.strip_prefix("localhost").unwrap_or(uri);
    if path.starts_with('/') && path.as_bytes().get(2) == Some(&b':') {
        return decode_uri_path(&path[1..]);
    }
    if path.starts_with("//") || path.len() > 4096 {
        return None;
    }
    decode_uri_path(path)
}

fn decode_uri_path(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = hex_value(*bytes.get(index + 1)?)?;
            let low = hex_value(*bytes.get(index + 2)?)?;
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    let path = String::from_utf8(decoded).ok()?;
    if path.len() <= 4096 && !path.contains(['\0', '\r', '\n']) {
        Some(path)
    } else {
        None
    }
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn decode_base64(input: &str) -> Option<String> {
    if input.len() > 5464 || !input.len().is_multiple_of(4) {
        return None;
    }
    let mut bytes = Vec::with_capacity(input.len() / 4 * 3);
    let (chunks, _) = input.as_bytes().as_chunks::<4>();
    for (index, chunk) in chunks.iter().enumerate() {
        let last = index + 1 == chunks.len();
        let a = base64_value(chunk[0])?;
        let b = base64_value(chunk[1])?;
        let c = if chunk[2] == b'=' && last {
            0
        } else {
            base64_value(chunk[2])?
        };
        let d = if chunk[3] == b'=' && last {
            0
        } else {
            base64_value(chunk[3])?
        };
        if (chunk[2] == b'=' && (!last || chunk[3] != b'=' || b & 15 != 0))
            || (chunk[3] == b'='
                && (!last || chunk[2] == b'=' && b & 15 != 0 || chunk[2] != b'=' && c & 3 != 0))
        {
            return None;
        }
        bytes.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            bytes.push((b << 4) | (c >> 2));
        }
        if chunk[3] != b'=' {
            bytes.push((c << 6) | d);
        }
    }
    String::from_utf8(bytes).ok()
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}
