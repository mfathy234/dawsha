//! Asciicast v2 lines: the header, timed events, resize data, markers, and UTF-8 handling for output bytes.

use serde_json::{json, Value};

/// A marker event (`"m"`) the timeline shows between output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    /// The user pressed Enter in an agent tab.
    Prompt,
    /// The agent asked for permission.
    Permission,
    /// The process ended.
    Exit,
    /// Recording was paused.
    Paused,
    /// Recording was resumed.
    Resumed,
    /// The size cap was reached and the recording stopped.
    Truncated,
}

impl Marker {
    /// The name written into the event's data.
    pub fn as_str(self) -> &'static str {
        match self {
            Marker::Prompt => "prompt",
            Marker::Permission => "permission",
            Marker::Exit => "exit",
            Marker::Paused => "paused",
            Marker::Resumed => "resumed",
            Marker::Truncated => "truncated",
        }
    }
}

/// The first line of a `.cast` file, with a trailing newline.
pub fn header_line(cols: u32, rows: u32, started_at: i64, title: &str) -> String {
    let header = json!({
        "version": 2,
        "width": cols,
        "height": rows,
        "timestamp": started_at.div_euclid(1000),
        "title": title,
        "env": { "TERM": "xterm-256color" },
    });
    format!("{header}\n")
}

/// Seconds for a millisecond offset, written the way JavaScript writes a number (`1.5`, `2`).
pub fn seconds_text(ms: u64) -> String {
    let whole = ms / 1000;
    let fraction = ms % 1000;
    if fraction == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{}", format!("{fraction:03}").trim_end_matches('0'))
    }
}

/// One event line: `[seconds, kind, data]`. `kind` is `o` (output), `r` (resize) or `m` (marker).
pub fn event_line(elapsed_ms: u64, kind: char, data: &str) -> String {
    format!(
        "[{},\"{}\",{}]\n",
        seconds_text(elapsed_ms),
        kind,
        Value::String(data.to_string())
    )
}

/// The data of a resize event: `COLSxROWS`.
pub fn resize_data(cols: u32, rows: u32) -> String {
    format!("{cols}x{rows}")
}

/// Turns output bytes into text. A character split across two chunks waits in `carry` for the next one,
/// and bytes that are not UTF-8 become U+FFFD.
pub fn decode_utf8(carry: &mut Vec<u8>, bytes: &[u8]) -> String {
    let mut buffer = std::mem::take(carry);
    buffer.extend_from_slice(bytes);
    let cut = match std::str::from_utf8(&buffer) {
        Ok(_) => buffer.len(),
        Err(error) if error.error_len().is_none() => error.valid_up_to(),
        Err(_) => buffer.len(),
    };
    *carry = buffer.split_off(cut);
    String::from_utf8_lossy(&buffer).into_owned()
}
