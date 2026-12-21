//! The real command runner: starts the program, reads its output with a size cap, and ends its whole tree on cancel or timeout.

use crate::exec::{CommandSpec, ExecOptions, ExecResult, TestExec};
use std::io::Read;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MAX_BUFFER: u64 = 8 * 1024 * 1024;
const KILL_GRACE: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(20);

/// Starts real programs. The child runs with no console window and no stdin.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemExec;

fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
}

fn read_capped(mut pipe: impl Read + Send + 'static) -> JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.by_ref().take(MAX_BUFFER).read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// Ends a child and, where the platform allows, everything it started.
fn kill_tree(child: &mut Child) {
    let pid = child.id();
    #[cfg(windows)]
    {
        let mut killer = Command::new("taskkill");
        hide_window(&mut killer);
        let _ = killer
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-KILL", &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

fn wait_for(child: &mut Child, limit: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + limit;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(POLL);
    }
}

fn spawn_error(program: &str, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        format!("{program} was not found on this computer.")
    } else {
        error.to_string()
    }
}

impl TestExec for SystemExec {
    fn run(&self, command: &CommandSpec, options: &ExecOptions) -> ExecResult {
        let mut process = Command::new(&command.program);
        hide_window(&mut process);
        process
            .args(&command.args)
            .envs(
                command
                    .env
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str())),
            )
            .current_dir(&command.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match process.spawn() {
            Ok(child) => child,
            Err(error) => {
                return ExecResult {
                    error: Some(spawn_error(&command.program, &error)),
                    ..ExecResult::default()
                }
            }
        };
        let out = child.stdout.take().map(read_capped);
        let err = child.stderr.take().map(read_capped);
        let started = Instant::now();
        let mut cancelled = false;
        let (status, timed_out) = loop {
            if let Ok(Some(status)) = child.try_wait() {
                break (Some(status), false);
            }
            if options.cancel.is_cancelled() {
                cancelled = true;
                kill_tree(&mut child);
                break (wait_for(&mut child, KILL_GRACE), false);
            }
            if started.elapsed() >= options.timeout {
                kill_tree(&mut child);
                break (wait_for(&mut child, KILL_GRACE), true);
            }
            thread::sleep(POLL);
        };
        let stdout = out
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        let stderr = err
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        if cancelled {
            return ExecResult {
                code: None,
                stdout,
                stderr,
                error: None,
                cancelled: true,
            };
        }
        ExecResult {
            code: if timed_out {
                None
            } else {
                status.and_then(|s| s.code())
            },
            stdout,
            stderr,
            error: timed_out.then(|| "The test run took too long and was stopped.".to_owned()),
            cancelled: false,
        }
    }
}
