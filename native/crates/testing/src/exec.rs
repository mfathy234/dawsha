//! The contract a test command runs through. The real runner starts processes; tests inject fakes that answer from files.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// A flag that ends a run in flight. Clones share the flag.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    /// A token that is not cancelled.
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the run holding this token to stop.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Whether a stop was asked for.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// One program to run: an argument vector (never a shell string), environment additions and a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
}

/// What a finished command left behind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecResult {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    /// A sentence for the person when the command could not run or was stopped for taking too long.
    pub error: Option<String>,
    pub cancelled: bool,
}

/// How long a command may run, and the token that ends it early.
#[derive(Clone, Debug)]
pub struct ExecOptions {
    pub cancel: CancelToken,
    pub timeout: Duration,
}

/// Runs one command and returns what it printed.
pub trait TestExec: Send + Sync {
    /// Runs `command` under `options`; a cancelled run returns with `cancelled` set.
    fn run(&self, command: &CommandSpec, options: &ExecOptions) -> ExecResult;
}
