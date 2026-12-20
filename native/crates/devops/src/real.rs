//! The command runner the app uses: starts each program with std::process::Command, never through a shell, and stops it at the timeout.

use crate::transport::{CliCall, CliReply, CliRunner};
use std::io::{ErrorKind, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Runs real programs for the DevOps providers.
#[derive(Clone, Copy, Debug, Default)]
pub struct RealCli;

impl CliRunner for RealCli {
    fn run(&self, call: &CliCall<'_>) -> CliReply {
        run_program(call)
    }
}

fn run_program(call: &CliCall<'_>) -> CliReply {
    let mut command = Command::new(call.program);
    command.args(call.args);
    command.envs(
        call.env
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str())),
    );
    if !call.cwd.is_empty() {
        command.current_dir(call.cwd);
    }
    command.stdin(if call.stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    hide_window(&mut command);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return start_failure(&error),
    };
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), call.stdin) {
        let bytes = input.as_bytes().to_vec();
        thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
    }
    let stdout_reader = child.stdout.take().map(read_to_text);
    let stderr_reader = child.stderr.take().map(read_to_text);
    match wait_with_timeout(&mut child, call.timeout_ms) {
        Some(status) => {
            let stdout = join_text(stdout_reader);
            let stderr = join_text(stderr_reader);
            CliReply {
                ok: status.success(),
                missing: false,
                stdout,
                message: stderr.trim().to_owned(),
            }
        }
        None => CliReply {
            ok: false,
            missing: false,
            stdout: String::new(),
            message: "The command timed out.".to_owned(),
        },
    }
}

fn start_failure(error: &std::io::Error) -> CliReply {
    let missing = error.kind() == ErrorKind::NotFound;
    CliReply {
        ok: false,
        missing,
        stdout: String::new(),
        message: if missing {
            String::new()
        } else {
            "The command could not start.".to_owned()
        },
    }
}

fn read_to_text<R: Read + Send + 'static>(mut reader: R) -> JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = reader.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn join_text(handle: Option<JoinHandle<String>>) -> String {
    handle
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default()
}

/// Polls the child until it exits. At the deadline it is killed and None is returned.
fn wait_with_timeout(child: &mut Child, timeout_ms: u64) -> Option<ExitStatus> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {}
            Err(_) => return None,
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

#[cfg(windows)]
fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_window(_command: &mut Command) {}
