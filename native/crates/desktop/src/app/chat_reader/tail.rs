//! Reads appended complete log lines while retaining only a file offset, never the text.

use std::fs;
use std::path::Path;

const WORKER_LOG_MAX_BYTES: u64 = 8 * 1024 * 1024;
/// A single record longer than this is skipped.
const LINE_MAX_BYTES: u64 = 64 * 1024 * 1024;
/// How much one pass reads, so a long session fills the panel in steps.
pub(super) const READ_BUDGET: u64 = 64 * 1024 * 1024;

/// Where a log was read up to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Cursor {
    offset: u64,
    modified: std::time::SystemTime,
}

impl Cursor {
    pub(super) fn offset(&self) -> u64 {
        self.offset
    }

    /// Whether a log of this size and time was read to its end.
    pub(super) fn is_at(&self, (size, modified): (u64, std::time::SystemTime)) -> bool {
        self.offset == size && self.modified == modified
    }

    /// Whether the log had not been written for `quiet` when it was last read.
    pub(super) fn rested(&self, quiet: std::time::Duration) -> bool {
        self.modified.elapsed().is_ok_and(|since| since >= quiet)
    }
}

/// Newly available complete log records and whether the path must be reparsed from a tail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct WorkerDelta {
    /// Newly read UTF-8 log records.
    pub text: String,
    /// The file was first seen, replaced or truncated.
    pub reset: bool,
    /// The file was longer than what is read, so its older part was left out.
    pub cut: bool,
    /// Whole lines are still waiting after this piece.
    pub more: bool,
    /// The bytes this piece moved past.
    pub used: u64,
}

/// Whether the log has something `cursor` has not come to.
pub(super) fn unread(path: &Path, cursor: Option<&Cursor>) -> bool {
    fs::metadata(path).is_ok_and(|now| now.len() > cursor.map_or(0, |at| at.offset))
}

/// The whole lines from `offset`, at most a piece of them, and where the next piece starts.
fn piece(path: &Path, offset: u64, size: u64) -> Result<(String, u64), String> {
    let failed = |_| "A session log could not be read.".to_string();
    let end = size.min(offset.saturating_add(WORKER_LOG_MAX_BYTES));
    let mut read = dawsha_timeline::log_tail::read_lines(path, offset, end).map_err(failed)?;
    if read.used == 0 && end < size {
        // One record longer than a piece, such as a pasted picture.
        let end = size.min(offset.saturating_add(LINE_MAX_BYTES));
        read = dawsha_timeline::log_tail::read_lines(path, offset, end).map_err(failed)?;
        if read.used == 0 && end < size {
            return Ok((String::new(), end));
        }
    }
    Ok((read.text, offset.saturating_add(read.used)))
}

/// Reads the next complete lines after `cursor`, and moves it past them. A log seen for the first
/// time starts at its beginning when `whole`, and at its newest part otherwise.
pub(super) fn read_delta(
    path: &Path,
    cursor: &mut Option<Cursor>,
    whole: bool,
) -> Result<WorkerDelta, String> {
    let metadata =
        fs::metadata(path).map_err(|_| "A session log could not be inspected.".to_string())?;
    let size = metadata.len();
    let modified = metadata
        .modified()
        .map_err(|_| "A session log modification time could not be read.".to_string())?;
    let (start, reset) = match *cursor {
        Some(saved) if size >= saved.offset && modified >= saved.modified => (saved.offset, false),
        _ if whole => (0, true),
        _ => (size.saturating_sub(WORKER_LOG_MAX_BYTES), true),
    };
    let cut = reset && start > 0;
    let (mut text, offset) = piece(path, start, size)?;
    if cut {
        let first_line = text.find('\n').map_or(text.len(), |index| index + 1);
        text.drain(..first_line);
    }
    let used = offset.saturating_sub(start);
    let more = used > 0 && offset < size;
    *cursor = Some(Cursor { offset, modified });
    Ok(WorkerDelta {
        text,
        reset,
        cut,
        more,
        used,
    })
}

#[cfg(test)]
mod tests {
    //! Log readers return only newly appended complete records.

    use super::read_delta;
    use std::io::Write;

    #[test]
    fn worker_log_reads_complete_appended_lines_incrementally() {
        let path =
            std::env::temp_dir().join(format!("dawsha-worker-tail-{}.jsonl", std::process::id()));
        std::fs::write(&path, "first\n").expect("write initial log");
        let mut cursor = None;
        let mut read = || read_delta(&path, &mut cursor, true).expect("read log").text;
        assert_eq!(read(), "first\n");
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("open log");
        file.write_all(b"second").expect("append partial record");
        assert_eq!(read(), "");
        file.write_all(b"\n").expect("finish record");
        assert_eq!(read(), "second\n");
        std::fs::remove_file(path).expect("remove temp log");
    }
}
