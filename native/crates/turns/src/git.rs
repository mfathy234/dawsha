//! Runs git for one repository with a time limit, and finds the repository root of a folder.

use crate::process::hide_window;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Time allowed for quick reads such as `show` and `rev-parse`.
pub const QUICK: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(20);

/// What one git call produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// False when git failed, timed out or could not start.
    pub ok: bool,
    pub stdout: String,
    /// Stderr, or stdout, or the failure reason, in that order.
    pub message: String,
}

/// Runs `git` in `root`. `literal` turns on literal pathspecs, so a path with glob characters matches only itself.
pub fn git(root: &Path, args: &[&str], timeout: Duration, literal: bool) -> Outcome {
    git_with_env(root, args, timeout, literal, &[])
}

/// Like `git`, with extra environment variables for this call only, such as a throwaway `GIT_INDEX_FILE`.
pub fn git_with_env(
    root: &Path,
    args: &[&str],
    timeout: Duration,
    literal: bool,
    env: &[(&str, &str)],
) -> Outcome {
    if let Err(message) = dawsha_git::check_local(root) {
        return Outcome {
            ok: false,
            stdout: String::new(),
            message,
        };
    }
    let mut full: Vec<&str> = Vec::new();
    if literal {
        full.push("--literal-pathspecs");
    }
    full.extend(["-c", "core.quotepath=false"]);
    full.extend(dawsha_git::READ_ONLY_SAFE);
    full.extend(args);
    let mut command = Command::new("git");
    command
        .args(&full)
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_window(&mut command);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return Outcome {
                ok: false,
                stdout: String::new(),
                message: error.to_string(),
            }
        }
    };
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let out_reader = thread::spawn(move || read_all(out_pipe));
    let err_reader = thread::spawn(move || read_all(err_pipe));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status.success()),
            Ok(None) if started.elapsed() < timeout => thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let stdout = out_reader.join().unwrap_or_default();
    let stderr = err_reader.join().unwrap_or_default();
    let ok = status == Some(true);
    let message = match (stderr.trim(), stdout.trim()) {
        ("", "") if status.is_none() => "git timed out.".to_string(),
        ("", "") => String::new(),
        (err, _) if !err.is_empty() => err.to_string(),
        (_, out) => out.to_string(),
    };
    Outcome {
        ok,
        stdout,
        message,
    }
}

fn read_all(pipe: Option<impl Read>) -> String {
    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe {
        let _ = pipe.read_to_end(&mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The top folder of the repository that holds `folder`, or None when it is not inside one.
pub fn repo_root(folder: &str) -> Option<PathBuf> {
    if folder.is_empty() {
        return None;
    }
    let result = git(
        Path::new(folder),
        &["rev-parse", "--show-toplevel"],
        QUICK,
        true,
    );
    let root = result.stdout.trim();
    (result.ok && !root.is_empty()).then(|| PathBuf::from(root))
}
