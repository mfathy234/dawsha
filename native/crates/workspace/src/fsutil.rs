//! Small file helpers shared by the workspace modules: modification times, UTF-8 text checks and text file reads.

use crate::read::{Unreadable, MAX_READ_BYTES};
use std::fs::{self, Metadata};
use std::path::Path;
use std::time::UNIX_EPOCH;

/// The modification time in milliseconds since the Unix epoch, as the renderer compares it; 0 when the platform has none.
pub(crate) fn mtime_ms(info: &Metadata) -> f64 {
    info.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

/// The text of a file's bytes when they are UTF-8 with no NUL bytes; otherwise why they cannot be shown.
pub(crate) fn decode_text(bytes: &[u8]) -> Result<String, Unreadable> {
    if bytes.contains(&0) {
        return Err(Unreadable::Binary);
    }
    std::str::from_utf8(bytes)
        .map(str::to_string)
        .map_err(|_| Unreadable::Encoding)
}

/// A regular file under the read cap that is valid UTF-8 without NUL bytes; None for anything else.
pub(crate) fn text_file(path: &Path) -> Option<String> {
    let info = fs::metadata(path).ok()?;
    if !info.is_file() || info.len() > MAX_READ_BYTES {
        return None;
    }
    decode_text(&fs::read(path).ok()?).ok()
}
