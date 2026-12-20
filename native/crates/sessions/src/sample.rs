//! Reading a session file for the index: the whole file when it is small, else its head and its tail.

use dawsha_agents::scan::read_range;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Files up to this size are read whole.
const WHOLE_BYTES: u64 = 6 * 1024 * 1024;
/// How much of a bigger file is read from its start, and from its end.
const EDGE_BYTES: u64 = 256 * 1024;

/// The text read from a session file, and how much of the file it stands for.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub text: String,
    /// Whole file: 1. Head and tail only: the file's size over the bytes read, to scale counts up.
    pub scale: f64,
}

/// Reads the text of a session file of `size` bytes, whole or as its head and tail.
pub fn sample(path: &Path, size: u64) -> io::Result<Sample> {
    if size <= WHOLE_BYTES {
        let bytes = fs::read(path)?;
        return Ok(Sample {
            text: String::from_utf8_lossy(&bytes).into_owned(),
            scale: 1.0,
        });
    }
    let head = read_range(path, 0, EDGE_BYTES)?;
    let tail = read_range(path, size.saturating_sub(EDGE_BYTES), EDGE_BYTES)?;
    Ok(Sample {
        text: format!("{head}\n{tail}"),
        scale: size as f64 / (EDGE_BYTES * 2) as f64,
    })
}

/// Milliseconds since the epoch for a file's modified time, clamped to zero before the epoch.
pub fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}
