//! LSP base-protocol framing: a `Content-Length` header block, a blank line, then one JSON body.

use serde_json::Value;
use std::io::{BufRead, Read};

/// The largest message accepted from a server.
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

/// Encodes one message as a framed byte sequence.
pub fn encode(message: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(message).unwrap_or_default();
    let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    frame.extend_from_slice(&body);
    frame
}

/// Reads one framed message. Returns Ok(None) when the stream ends cleanly before a header.
pub fn read_frame(reader: &mut impl BufRead) -> Result<Option<Value>, String> {
    let mut length: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let read = reader
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return if length.is_none() {
                Ok(None)
            } else {
                Err(
                    "The language server closed the connection in the middle of a message."
                        .to_string(),
                )
            };
        }
        let header = line.trim_end_matches(['\r', '\n']);
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                length = Some(value.trim().parse::<usize>().map_err(|_| {
                    "A language server sent an invalid Content-Length.".to_string()
                })?);
            }
        }
    }
    let length = length
        .ok_or_else(|| "A language server message arrived without Content-Length.".to_string())?;
    if length > MAX_FRAME_BYTES {
        return Err("A language server message is too large.".to_string());
    }
    let mut body = vec![0; length];
    reader
        .by_ref()
        .take(length as u64)
        .read_exact(&mut body)
        .map_err(|_| {
            "The language server closed the connection in the middle of a message.".to_string()
        })?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|_| "A language server sent invalid JSON.".to_string())
}
