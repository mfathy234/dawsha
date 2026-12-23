//! Runs git for missions: no shell, no hooks, no prompts, no inherited environment beyond the worker allow-list, with a timeout.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Default wait for one git command.
pub const GIT_TIMEOUT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(10);
const MAX_OUTPUT: usize = 8 * 1024 * 1024;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A failed git command: git's own first lines of stderr, or a generic sentence when git said nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitError {
    pub message: String,
    pub stderr: String,
}

/// Git object ids are 40 or 64 lowercase hex digits.
pub fn is_oid(text: &str) -> bool {
    crate::store::is_object_id(text)
}

fn hooks_path() -> &'static str {
    if cfg!(windows) {
        "NUL"
    } else {
        "/dev/null"
    }
}

/// Runs git in `cwd` with `env` on top of a cleared environment; `input` is written to stdin. Returns stdout bytes.
pub fn git_bytes(
    cwd: &Path,
    args: &[&str],
    env: &[(String, String)],
    input: Option<&[u8]>,
    timeout: Duration,
) -> Result<Vec<u8>, GitError> {
    dawsha_git::check_local(cwd).map_err(|message| GitError {
        stderr: message.clone(),
        message,
    })?;
    let hooks = format!("core.hooksPath={}", hooks_path());
    let mut command = Command::new("git");
    command
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .envs([
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GIT_NO_REPLACE_OBJECTS", "1"),
            ("GIT_NO_LAZY_FETCH", "1"),
        ])
        .args([
            "--literal-pathspecs",
            "-c",
            &hooks,
            "-c",
            "core.fsmonitor=false",
            "-c",
            "commit.gpgSign=false",
            "-c",
            "core.protectNTFS=true",
            "-c",
            "core.quotepath=false",
        ])
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let fail = |stderr: String| GitError {
        message: first_lines(&stderr).unwrap_or_else(|| "Git could not run.".into()),
        stderr,
    };
    let mut child = command.spawn().map_err(|_| fail(String::new()))?;
    let mut stdin = child.stdin.take();
    let payload = input.map(<[u8]>::to_vec).unwrap_or_default();
    let writer = thread::spawn(move || {
        if let Some(stdin) = stdin.as_mut() {
            let _ = stdin.write_all(&payload);
        }
        drop(stdin);
    });
    let out_reader = read_pipe(child.stdout.take());
    let err_reader = read_pipe(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < timeout => thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let _ = writer.join();
    let stdout = out_reader.join().unwrap_or_default();
    let stderr = String::from_utf8_lossy(&err_reader.join().unwrap_or_default()).into_owned();
    match status {
        Some(status) if status.success() && stdout.len() <= MAX_OUTPUT => Ok(stdout),
        Some(status) if status.success() => Err(fail("Git's output is too large.".into())),
        _ => Err(fail(stderr)),
    }
}

fn read_pipe<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    })
}

fn first_lines(stderr: &str) -> Option<String> {
    let text: String = stderr.trim().chars().take(600).collect();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Git output decoded as text, replacing any invalid UTF-8.
pub fn git_text(
    cwd: &Path,
    args: &[&str],
    env: &[(String, String)],
    timeout: Duration,
) -> Result<String, GitError> {
    git_bytes(cwd, args, env, None, timeout).map(|b| String::from_utf8_lossy(&b).into_owned())
}
