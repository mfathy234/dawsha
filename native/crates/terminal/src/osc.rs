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

/// Incrementally parses OSC data without retaining a sequence larger than 8 KiB.
#[derive(Debug, Default)]
pub struct OscParser {
    data: Option<Vec<u8>>,
    escape: bool,
}

impl OscParser {
    /// Feeds PTY bytes and returns the complete, valid events in them.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<OscEvent> {
        let mut events = Vec::new();
        for byte in bytes {
            if self.data.is_none() {
                if self.escape && *byte == b']' {
                    self.data = Some(Vec::new());
                }
                self.escape = *byte == 0x1b;
                continue;
            }
            if *byte == 0x07 || self.escape && *byte == b'\\' {
                if let Some(data) = self.data.take() {
                    if let Some(event) = parse_event(&data) {
                        events.push(event);
                    }
                }
                self.escape = false;
            } else if let Some(data) = self.data.as_mut() {
                if self.escape {
                    data.push(0x1b);
                    self.escape = false;
                }
                data.push(*byte);
                if data.len() > OSC_MAX_BYTES {
                    self.data = None;
                }
            }
        }
        events
    }
}

fn parse_event(data: &[u8]) -> Option<OscEvent> {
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
        if parts.next().is_none()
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

/// The folder in a `file://` address. One on a network share or a device is dropped, judged after
/// decoding, because only looking at it would make Windows send the login proof to that host.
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
