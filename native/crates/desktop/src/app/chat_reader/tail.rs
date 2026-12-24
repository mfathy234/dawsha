//! Reads appended complete log lines while retaining only a file offset, never the text.

use std::fs;
use std::path::Path;

const WORKER_LOG_MAX_BYTES: u64 = 8 * 1024 * 1024;

/// Where a log was read up to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Cursor {
    offset: u64,
    modified: std::time::SystemTime,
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
}

/// Reads only the complete lines appended since `cursor`, and moves it past them.
pub(super) fn read_delta(path: &Path, cursor: &mut Option<Cursor>) -> Result<WorkerDelta, String> {
    let metadata =
        fs::metadata(path).map_err(|_| "A session log could not be inspected.".to_string())?;
    let size = metadata.len();
    let modified = metadata
        .modified()
        .map_err(|_| "A session log modification time could not be read.".to_string())?;
    let (mut offset, reset) = match *cursor {
        Some(saved) if size >= saved.offset && modified >= saved.modified => (saved.offset, false),
        _ => (size.saturating_sub(WORKER_LOG_MAX_BYTES), true),
    };
    let mut text = String::new();
    let cut = reset && offset > 0;
    if cut {
        let end = size.min(offset.saturating_add(WORKER_LOG_MAX_BYTES));
        let read = dawsha_timeline::log_tail::read_lines(path, offset, end)
            .map_err(|_| "A worker log could not be read.".to_string())?;
        let first_line = read
            .text
            .find('\n')
            .map(|index| index + 1)
            .unwrap_or(read.text.len());
        text.push_str(read.text.get(first_line..).unwrap_or(""));
        offset = offset.saturating_add(read.used);
    } else if size > offset {
        let end = size.min(offset.saturating_add(WORKER_LOG_MAX_BYTES));
        let read = dawsha_timeline::log_tail::read_lines(path, offset, end)
            .map_err(|_| "A worker log could not be read.".to_string())?;
        text = read.text;
        offset = offset.saturating_add(read.used);
    }
    *cursor = Some(Cursor { offset, modified });
    Ok(WorkerDelta { text, reset, cut })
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
        let mut read = || read_delta(&path, &mut cursor).expect("read log").text;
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
