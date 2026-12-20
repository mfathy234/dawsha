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
    let mut command = match build_command(call) {
        Ok(command) => command,
        Err(reply) => return reply,
    };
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

/// Builds the command. `az` on Windows follows the Electron route: it is looked up on PATH and in
/// the Azure CLI folder, and when it is a batch file it runs through `cmd` only for the fixed
/// token arguments and only from a path without quotes, percent signs or line breaks.
fn build_command(call: &CliCall<'_>) -> Result<Command, CliReply> {
    if cfg!(windows) && call.program == "az" {
        return az_command(call.args);
    }
    let mut command = Command::new(call.program);
    command.args(call.args);
    Ok(command)
}

fn az_command(args: &[String]) -> Result<Command, CliReply> {
    let refused = CliReply {
        ok: false,
        missing: false,
        stdout: String::new(),
        message: String::new(),
    };
    let Some(file) = find_az() else {
        return Err(CliReply {
            missing: true,
            ..refused
        });
    };
    let shown = file.to_string_lossy().into_owned();
    let batch = file
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    if !batch {
        let mut command = Command::new(&file);
        command.args(args);
        return Ok(command);
    }
    let token_only = args
        .iter()
        .map(String::as_str)
        .eq(crate::azure_cli::TOKEN_ARGS);
    if !token_only || shown.contains(['"', '%', '\r', '\n']) {
        return Err(refused);
    }
    let shell = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".to_owned());
    let mut command = Command::new(shell);
    let line = format!(
        "/d /s /c \"\"{shown}\" {}\"",
        crate::azure_cli::TOKEN_ARGS.join(" ")
    );
    raw_arg(&mut command, &line);
    Ok(command)
}

#[cfg(windows)]
fn raw_arg(command: &mut Command, line: &str) {
    use std::os::windows::process::CommandExt;
    command.raw_arg(line);
}

#[cfg(not(windows))]
fn raw_arg(command: &mut Command, line: &str) {
    command.args(line.split(' '));
}

/// Finds `az`: PATH entries (bare name with each PATHEXT extension), then the Azure CLI `wbin`
/// folders under Program Files.
pub fn find_az() -> Option<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for base in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(base) {
            dirs.push(
                std::path::Path::new(&root)
                    .join("Microsoft SDKs")
                    .join("Azure")
                    .join("CLI2")
                    .join("wbin"),
            );
        }
    }
    let exts: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned())
        .split(';')
        .filter(|e| !e.is_empty())
        .map(str::to_owned)
        .collect();
    dirs.iter().find_map(|dir| {
        exts.iter()
            .map(|ext| dir.join(format!("az{ext}")))
            .find(|path| path.is_file())
    })
}
