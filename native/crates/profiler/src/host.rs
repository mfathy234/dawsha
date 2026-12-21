//! Runs trace parsing off the caller's thread with a time limit. The Electron app ran this in a utility process; here it is a thread that is abandoned past the limit.

use crate::speedscope::FlameData;
use crate::trace_file::parse_trace_file;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// How long a trace may take to read before the read is given up.
pub const PARSE_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// Turns a trace file into its call tree.
pub type TraceParser = Arc<dyn Fn(&Path) -> Result<FlameData, String> + Send + Sync>;

/// The parser the app uses: each read runs on its own thread and is refused past [`PARSE_TIMEOUT`].
pub fn threaded_parser() -> TraceParser {
    threaded_parser_with(PARSE_TIMEOUT)
}

/// The same as [`threaded_parser`] with a chosen limit.
pub fn threaded_parser_with(limit: Duration) -> TraceParser {
    Arc::new(move |file: &Path| {
        let (sender, receiver) = mpsc::channel();
        let path: PathBuf = file.to_path_buf();
        thread::spawn(move || {
            let _ = sender.send(parse_trace_file(&path));
        });
        match receiver.recv_timeout(limit) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => Err("Reading the trace took too long.".to_owned()),
            Err(RecvTimeoutError::Disconnected) => Err("The trace reader stopped.".to_owned()),
        }
    })
}
