//! One git call with the result shape the worktree code reads: success, trimmed output and a message for failures.

use dawsha_git::run_git;
use std::path::Path;
use std::time::Duration;

/// The wait for a local git command in the worktree code.
pub const GIT_TIMEOUT: Duration = Duration::from_secs(20);
/// The wait for a command that may talk to a remote.
pub const NETWORK_TIMEOUT: Duration = Duration::from_secs(60);
/// The wait for `git worktree add` and `git worktree remove`, which can be slow on a large checkout.
pub const SLOW_TIMEOUT: Duration = Duration::from_secs(60);
/// The wait for a fetch of every remote branch.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(90);

/// The outcome of one git call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRun {
    pub ok: bool,
    /// Standard output, trimmed.
    pub stdout: String,
    /// The first useful line of the error, or the output when git failed without one.
    pub message: String,
}

/// Runs git in `folder` and returns its outcome; a failure to start git is a failed run.
pub fn git(folder: &Path, args: &[&str], timeout: Duration) -> GitRun {
    match run_git(folder, args, timeout) {
        Ok(output) => GitRun {
            ok: true,
            stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
            message: String::new(),
        },
        Err(message) => GitRun {
            ok: false,
            stdout: String::new(),
            message,
        },
    }
}

impl GitRun {
    /// The output, or the given text when the run failed without a message.
    pub fn error_or(&self, fallback: &str) -> String {
        if self.message.is_empty() {
            fallback.to_string()
        } else {
            self.message.clone()
        }
    }
}

/// Whether a value is a full 40-digit hexadecimal commit id, as a pull request reports its head.
pub fn is_full_sha(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}
