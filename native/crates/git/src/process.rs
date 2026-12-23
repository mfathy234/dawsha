//! Runs git as a child process the way the Electron main process does: literal pathspecs, no prompts, hidden window.

use crate::locality::{check_local, READ_ONLY_SAFE};
use std::io::{self, Read, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// The wait for a git command that reads repository state, as the Electron repository helpers use.
pub const QUICK_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(10);
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Runs `git` in `folder` with the given arguments and returns its output, or the first useful line of its error.
pub fn run_git(folder: &Path, args: &[&str], timeout: Duration) -> Result<Output, String> {
    check_local(folder)?;
    let mut command = Command::new("git");
    command
        .args(["--literal-pathspecs", "-c", "core.quotepath=false"])
        .args(READ_ONLY_SAFE)
        .args(args)
        .current_dir(folder)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let mut child = command
        .spawn()
        .map_err(|_| "Could not start Git.".to_string())?;
    let stdout = read_in_background(child.stdout.take());
    let stderr = read_in_background(child.stderr.take());
    let status = wait_for_exit(&mut child, timeout)?;
    let output = Output {
        status,
        stdout: join_pipe(stdout)?,
        stderr: join_pipe(stderr)?,
    };
    if output.stdout.len() > MAX_OUTPUT_BYTES {
        return Err("Git's output is too large.".to_string());
    }
    if output.status.success() {
        Ok(output)
    } else {
        Err(error_text(&output))
    }
}

/// Runs Git with bounded patch input sent to stdin.
pub fn run_git_input(
    folder: &Path,
    args: &[&str],
    input: &[u8],
    timeout: Duration,
) -> Result<Output, String> {
    check_local(folder)?;
    let mut command = Command::new("git");
    command
        .args(["--literal-pathspecs", "-c", "core.quotepath=false"])
        .args(READ_ONLY_SAFE)
        .args(args)
        .current_dir(folder)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let mut child = command
        .spawn()
        .map_err(|_| "Could not start Git.".to_string())?;
    let stdout = read_in_background(child.stdout.take());
    let stderr = read_in_background(child.stderr.take());
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Could not send the patch to Git.".to_string())?;
    let patch = input.to_vec();
    let writer = thread::spawn(move || stdin.write_all(&patch));
    let status = match wait_for_exit(&mut child, timeout) {
        Ok(status) => status,
        Err(error) => {
            match writer.join() {
                Ok(Ok(())) | Ok(Err(_)) => {}
                Err(_) => return Err("Could not send the patch to Git.".to_string()),
            }
            return Err(error);
        }
    };
    writer
        .join()
        .map_err(|_| "Could not send the patch to Git.".to_string())?
        .map_err(|_| "Could not send the patch to Git.".to_string())?;
    let output = Output {
        status,
        stdout: join_pipe(stdout)?,
        stderr: join_pipe(stderr)?,
    };
    if output.stdout.len() > MAX_OUTPUT_BYTES {
        return Err("Git's output is too large.".to_string());
    }
    if output.status.success() {
        Ok(output)
    } else {
        Err(error_text(&output))
    }
}

fn read_in_background<R: Read + Send + 'static>(
    pipe: Option<R>,
) -> JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            pipe.read_to_end(&mut bytes)?;
        }
        Ok(bytes)
    })
}

fn join_pipe(handle: JoinHandle<io::Result<Vec<u8>>>) -> Result<Vec<u8>, String> {
    handle
        .join()
        .map_err(|_| "Could not read Git's output.".to_string())?
        .map_err(|_| "Could not read Git's output.".to_string())
}

fn wait_for_exit(child: &mut Child, timeout: Duration) -> Result<ExitStatus, String> {
    let started = Instant::now();
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|_| "Could not read Git's result.".to_string())?
        {
            return Ok(status);
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Git took too long to respond.".to_string());
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn error_text(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let text = stderr.trim();
    if !text.is_empty() {
        return text.to_string();
    }
    let text = stdout.trim();
    if !text.is_empty() {
        return text.to_string();
    }
    "Git command failed.".to_string()
}
