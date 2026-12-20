//! The verification gate: runs a task's command in a throwaway checkout at the worker's checkpoint and reports whether it passed.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::git::{git_text, is_oid};
use crate::limits::truncate_utf16;
use crate::model::{valid_verify_command, VerifyStatus};
use crate::paths::{is_absolute, unique_name};
use crate::provider::{kill_tree, worker_environment};

/// Longest a verification command may run.
pub const VERIFY_TIMEOUT: Duration = Duration::from_secs(60);
/// Most output kept from a verification command, in UTF-16 units.
pub const VERIFY_OUTPUT_CHARS: usize = 16 * 1024;
const REMOVE_ATTEMPTS: u32 = 3;
const REMOVE_WAIT: Duration = Duration::from_millis(300);
const GIT_WAIT: Duration = Duration::from_secs(30);

/// What the gate needs to run one check.
#[derive(Debug, Clone)]
pub struct VerifyInput {
    pub repo: PathBuf,
    pub sha: String,
    pub command: String,
    pub root_dir: PathBuf,
    pub timeout: Option<Duration>,
    pub cancel: Option<Arc<AtomicBool>>,
}

/// The gate's verdict. `Error` means the gate could not run at all; `Failed` means the command ran and did not pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyResult {
    pub status: VerifyStatus,
    pub output: String,
}

fn shell(
    command: &str,
    cwd: &Path,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> VerifyResult {
    let env = worker_environment(&|name| std::env::var(name).ok(), "");
    let mut process = if cfg!(windows) {
        let mut c = Command::new("cmd");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.raw_arg("/d /s /c \"").raw_arg(command).raw_arg("\"");
        }
        c
    } else {
        let mut c = Command::new("sh");
        c.arg("-c").arg(command);
        c
    };
    process
        .env_clear()
        .envs(env)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match process.spawn() {
        Ok(child) => child,
        Err(error) => {
            return VerifyResult {
                status: VerifyStatus::Error,
                output: format!("Could not start the command: {error}"),
            }
        }
    };
    let buffer = Arc::new(Mutex::new(String::new()));
    let clipped = Arc::new(AtomicBool::new(false));
    let readers: Vec<_> = [
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .map(|mut pipe| {
        let (buffer, clipped) = (buffer.clone(), clipped.clone());
        thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                let text = String::from_utf8_lossy(&chunk[..n]).into_owned();
                let mut out = buffer.lock().unwrap_or_else(|e| e.into_inner());
                let room = VERIFY_OUTPUT_CHARS.saturating_sub(out.encode_utf16().count());
                if text.encode_utf16().count() > room {
                    clipped.store(true, Ordering::Relaxed);
                }
                out.push_str(truncate_utf16(&text, room));
            }
        })
    })
    .collect();
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) || started.elapsed() >= timeout
                {
                    timed_out = started.elapsed() >= timeout;
                    kill_tree(&mut child);
                    break child.wait().ok();
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break None,
        }
    };
    for reader in readers {
        let _ = reader.join();
    }
    let mut text = buffer.lock().map(|b| b.clone()).unwrap_or_default();
    if clipped.load(Ordering::Relaxed) {
        text.push_str("\n[output truncated]");
    }
    let (status, note) = if timed_out {
        (
            VerifyStatus::Failed,
            format!("Timed out after {} seconds.", timeout.as_secs()),
        )
    } else {
        match status {
            Some(s) if s.success() => (VerifyStatus::Passed, String::new()),
            Some(s) => (
                VerifyStatus::Failed,
                format!(
                    "Exited with code {}.",
                    s.code().map_or("null".to_string(), |c| c.to_string())
                ),
            ),
            None => (VerifyStatus::Failed, "Exited with code null.".into()),
        }
    };
    let joined = if note.is_empty() {
        text
    } else {
        format!("{text}\n{note}")
    };
    VerifyResult {
        status,
        output: joined.trim().to_string(),
    }
}

/// Runs a task's verification command in a throwaway detached checkout at the checkpoint, then removes the checkout.
pub fn run_verification(input: &VerifyInput) -> VerifyResult {
    if !is_absolute(&input.repo.to_string_lossy())
        || !is_absolute(&input.root_dir.to_string_lossy())
        || !is_oid(&input.sha)
        || !valid_verify_command(&input.command)
    {
        return VerifyResult {
            status: VerifyStatus::Error,
            output: "Invalid verification request.".into(),
        };
    }
    let env: Vec<(String, String)> = worker_environment(&|name| std::env::var(name).ok(), "");
    let checkout_root = input.root_dir.join(unique_name("verify-"));
    let cwd = checkout_root.join("checkout");
    if std::fs::create_dir_all(&checkout_root).is_err() {
        return VerifyResult {
            status: VerifyStatus::Error,
            output: "Could not prepare a clean checkout: the scratch folder is not writable."
                .into(),
        };
    }
    let cwd_text = cwd.to_string_lossy().into_owned();
    let added = git_text(
        &input.repo,
        &["worktree", "add", "--detach", &cwd_text, &input.sha],
        &env,
        GIT_WAIT,
    );
    let (result, added) = match added {
        Err(error) => (
            VerifyResult {
                status: VerifyStatus::Error,
                output: format!("Could not prepare a clean checkout: {}", error.message),
            },
            false,
        ),
        Ok(_) => (run_checkout(input, &cwd), true),
    };
    remove_checkout(&input.repo, &checkout_root, &cwd, added);
    result
}

fn run_checkout(input: &VerifyInput, cwd: &Path) -> VerifyResult {
    let cancel = input.cancel.as_deref();
    let timeout = input.timeout.unwrap_or(VERIFY_TIMEOUT);
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return VerifyResult {
            status: VerifyStatus::Error,
            output: "Stopped before the command ran.".into(),
        };
    }
    shell(&input.command, cwd, timeout, cancel)
}

/// Takes the checkout away: git first, several times because a stopped process may still hold files; then by hand, then a prune.
fn remove_checkout(repo: &Path, dir: &Path, cwd: &Path, added: bool) {
    let env: Vec<(String, String)> = worker_environment(&|name| std::env::var(name).ok(), "");
    let cwd_text = cwd.to_string_lossy().into_owned();
    if added {
        for _ in 0..REMOVE_ATTEMPTS {
            if git_text(
                repo,
                &["worktree", "remove", "--force", &cwd_text],
                &env,
                GIT_WAIT,
            )
            .is_ok()
            {
                break;
            }
            thread::sleep(REMOVE_WAIT);
        }
    }
    for _ in 0..REMOVE_ATTEMPTS {
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            break;
        }
        thread::sleep(REMOVE_WAIT);
    }
    if added {
        let _ = git_text(repo, &["worktree", "prune"], &env, GIT_WAIT);
    }
}

/// Removes `verify-*` folders an earlier run left behind and prunes the repositories' registrations of them. Returns how many were removed.
pub fn sweep_verify_dirs(root: &Path, repos: &[PathBuf]) -> usize {
    let Ok(entries) = std::fs::read_dir(root) else {
        return 0;
    };
    let names: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("verify-"))
        })
        .collect();
    for name in &names {
        let _ = std::fs::remove_dir_all(name);
    }
    if !names.is_empty() {
        let env: Vec<(String, String)> = worker_environment(&|name| std::env::var(name).ok(), "");
        for repo in repos {
            let _ = git_text(repo, &["worktree", "prune"], &env, GIT_WAIT);
        }
    }
    names.len()
}
