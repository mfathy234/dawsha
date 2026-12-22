//! Caches bounded incremental worker log tails without holding locks during file access.

use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

const WORKER_LOG_MAX_BYTES: u64 = 8 * 1024 * 1024;
const WORKER_LOG_MAX_USIZE: usize = 8 * 1024 * 1024;

#[derive(Clone)]
struct CachedLog {
    path: std::path::PathBuf,
    offset: u64,
    text: String,
}

static WORKER_LOGS: OnceLock<Mutex<std::collections::HashMap<String, CachedLog>>> = OnceLock::new();

pub(super) fn read_worker_text(path: &Path) -> Result<String, String> {
    let cache = WORKER_LOGS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let key = path.to_string_lossy().into_owned();
    let previous = cache
        .lock()
        .map_err(|_| "The worker log cache is unavailable.".to_string())?
        .get(&key)
        .cloned();
    let size = fs::metadata(path)
        .map_err(|_| "A worker log could not be inspected.".to_string())?
        .len();
    let (mut offset, mut text) = match previous {
        Some(saved) if saved.path == path && size >= saved.offset => (saved.offset, saved.text),
        _ => (size.saturating_sub(WORKER_LOG_MAX_BYTES), String::new()),
    };
    if text.is_empty() && offset > 0 {
        let initial_end = size.min(offset.saturating_add(WORKER_LOG_MAX_BYTES));
        let initial = dawsha_timeline::log_tail::read_lines(path, offset, initial_end)
            .map_err(|_| "A worker log could not be read.".to_string())?;
        #[allow(clippy::map_or_identity)]
        let first_line = initial
            .text
            .find('\n')
            .map(|index| index + 1)
            .map_or(initial.text.len(), |index| index);
        text.push_str(initial.text.get(first_line..).map_or("", |value| value));
        offset = offset.saturating_add(initial.used);
    } else if size > offset {
        let end = size.min(offset.saturating_add(WORKER_LOG_MAX_BYTES));
        let appended = dawsha_timeline::log_tail::read_lines(path, offset, end)
            .map_err(|_| "A worker log could not be read.".to_string())?;
        text.push_str(&appended.text);
        offset = offset.saturating_add(appended.used);
    }
    if text.len() > WORKER_LOG_MAX_USIZE {
        let trim = text.len().saturating_sub(WORKER_LOG_MAX_USIZE);
        if let Some(line) = text
            .get(trim..)
            .and_then(|tail| tail.find('\n'))
            .map(|index| trim + index + 1)
        {
            text = text.get(line..).map_or("", |value| value).to_string();
        }
    }
    let mut logs = cache
        .lock()
        .map_err(|_| "The worker log cache is unavailable.".to_string())?;
    if logs.len() >= 120 && !logs.contains_key(&key) {
        if let Some(oldest) = logs.keys().next().cloned() {
            logs.remove(&oldest);
        }
    }
    logs.insert(
        key,
        CachedLog {
            path: path.to_path_buf(),
            offset,
            text: text.clone(),
        },
    );
    Ok(text)
}

#[cfg(test)]
mod tests {
    //! Worker log tails read only appended complete records.

    use super::read_worker_text;
    use std::io::Write;

    #[test]
    fn worker_log_reads_complete_appended_lines_incrementally() {
        let path =
            std::env::temp_dir().join(format!("dawsha-worker-tail-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        std::fs::write(&path, "first\n").expect("write initial log");
        assert_eq!(
            read_worker_text(&path).expect("read initial log"),
            "first\n"
        );
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("open log");
        file.write_all(b"second").expect("append partial record");
        assert_eq!(
            read_worker_text(&path).expect("read partial log"),
            "first\n"
        );
        file.write_all(b"\n").expect("finish record");
        assert_eq!(
            read_worker_text(&path).expect("read complete record"),
            "first\nsecond\n"
        );
        std::fs::remove_file(path).expect("remove temp log");
    }
}
