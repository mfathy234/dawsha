//! Runs git for the file helpers without literal pathspecs, so glob magic (`:(glob)`) and commands such as `check-ignore` keep working.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;
const MAX_ERROR_BYTES: usize = 64 * 1024;
const POLL: Duration = Duration::from_millis(10);
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The result of one git command: its exit code (None when it was stopped), its output and whether the output was cut.
pub struct GitRun {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
    pub overflow: bool,
}

impl GitRun {
    /// Whether git exited with status zero.
    pub fn succeeded(&self) -> bool {
        self.code == Some(0)
    }
}

fn read_capped<R: Read + Send + 'static>(
    mut pipe: R,
    cap: usize,
    overflow: Option<Arc<AtomicBool>>,
) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    let room = cap.saturating_sub(kept.len());
                    kept.extend_from_slice(&chunk[..read.min(room)]);
                    if read > room {
                        if let Some(flag) = &overflow {
                            flag.store(true, Ordering::SeqCst);
                        }
                    }
                }
            }
        }
        kept
    })
}

/// Runs git in `folder` with the given arguments, a time limit, and a cap on its output (the rest is drained and dropped).
pub fn run_git_plain(folder: &Path, args: &[&str], timeout: Duration) -> Result<GitRun, String> {
    dawsha_git::check_local(folder)?;
    let mut command = Command::new("git");
    command
        .args(["-c", "core.quotepath=false"])
        .args(dawsha_git::READ_ONLY_SAFE)
        .args(args)
        .current_dir(folder)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|_| "Could not start Git.".to_string())?;
    let overflow = Arc::new(AtomicBool::new(false));
    let out = child
        .stdout
        .take()
        .map(|pipe| read_capped(pipe, MAX_OUTPUT_BYTES, Some(Arc::clone(&overflow))));
    let err = child
        .stderr
        .take()
        .map(|pipe| read_capped(pipe, MAX_ERROR_BYTES, None));
    let started = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status.code();
        }
        if overflow.load(Ordering::SeqCst) || started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        thread::sleep(POLL);
    };
    let stdout = out
        .map(|handle| handle.join().unwrap_or_default())
        .unwrap_or_default();
    let stderr = err
        .map(|handle| handle.join().unwrap_or_default())
        .unwrap_or_default();
    Ok(GitRun {
        code,
        stdout,
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        overflow: overflow.load(Ordering::SeqCst),
    })
}
