//! DAP wire framing: `Content-Length: n`, a blank line, then n bytes of JSON (dap/framing.ts).

use serde_json::Value;

const MAX_BYTES: usize = 64 * 1024 * 1024;
const HEADER_END: &[u8] = b"\r\n\r\n";
const MALFORMED: &str = "The debug adapter sent a malformed message.";
const NOT_JSON: &str = "The debug adapter sent a message that is not JSON.";

/// Encodes one message with its header.
pub fn encode_message(message: &Value) -> Vec<u8> {
    let body = message.to_string().into_bytes();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(&body);
    out
}

/// Reads the `Content-Length` value from a header block, case-insensitively.
fn content_length(header: &str) -> Option<usize> {
    let lower = header.to_ascii_lowercase();
    let at = lower.find("content-length:")? + "content-length:".len();
    let digits: String = lower[at..]
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Splits a byte stream into messages. Chunks may end anywhere, including inside a multi-byte character.
#[derive(Debug, Default)]
pub struct FrameParser {
    buffer: Vec<u8>,
}

impl FrameParser {
    /// An empty parser.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds bytes and returns every complete message, or the error that ended the stream (the buffer is then dropped).
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Result<Value, String>> {
        self.buffer.extend_from_slice(chunk);
        let mut out = Vec::new();
        loop {
            let Some(end) = find(&self.buffer, HEADER_END) else {
                return out;
            };
            let header = String::from_utf8_lossy(&self.buffer[..end]).to_string();
            let size = match content_length(&header) {
                Some(size) if size <= MAX_BYTES => size,
                _ => {
                    self.buffer.clear();
                    out.push(Err(MALFORMED.to_string()));
                    return out;
                }
            };
            let start = end + HEADER_END.len();
            if self.buffer.len() < start + size {
                return out;
            }
            let body = self.buffer[start..start + size].to_vec();
            self.buffer.drain(..start + size);
            match serde_json::from_slice::<Value>(&body) {
                Ok(message) => out.push(Ok(message)),
                Err(_) => out.push(Err(NOT_JSON.to_string())),
            }
        }
    }
}
