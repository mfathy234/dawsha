//! Runs local tools (Docker, PowerShell, ps) with a timeout, a pinned environment and no inherited DOCKER_ settings (dockerCli.ts, serviceResources.ts).

use std::io::Read;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{ServiceError, ServiceResult};
use crate::run_launch::resolve_executable;

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BUFFER: usize = 2 * 1024 * 1024;
/// The local Docker engine. Pinned so a stray DOCKER_HOST can never point Dawsha at a remote machine.
pub const DOCKER_HOST: &str = if cfg!(windows) {
    "npipe:////./pipe/docker_engine"
} else {
    "unix:///var/run/docker.sock"
};

/// Runs a local program and returns its text. Implemented for real processes and for test fakes.
pub trait LocalCommands {
    /// Runs `file` with `args` and returns its output.
    fn run(&self, file: &str, args: &[String]) -> ServiceResult<String>;

    /// Follows a process's output until it exits or `stop` is set.
    fn follow(
        &self,
        _file: &str,
        _args: &[String],
        _stop: &AtomicBool,
        _line: &mut dyn FnMut(String),
    ) -> ServiceResult<()> {
        Err(ServiceError::new("This command cannot stream output."))
    }
}

/// The real runner: resolves the executable to an absolute path, clears DOCKER_ variables and enforces a timeout.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCommands;

fn absolute_executable(file: &str) -> ServiceResult<PathBuf> {
    resolve_executable(file)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| ServiceError::new("Local executable unavailable"))
}

fn read_limited(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut out = Vec::new();
        let _ = pipe
            .by_ref()
            .take(u64::try_from(MAX_BUFFER).unwrap_or(u64::MAX))
            .read_to_end(&mut out);
        out
    })
}

fn wait_with_timeout(child: &mut std::process::Child) -> ServiceResult<bool> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            return Err(ServiceError::new("Local command timed out"));
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Docker logs print both streams; their lines are merged by timestamp, keeping stream order for equal stamps.
fn merge_log_streams(stdout: &str, stderr: &str) -> String {
    let mut lines: Vec<(usize, &str)> = Vec::new();
    for (stream, text) in [stdout, stderr].iter().enumerate() {
        lines.extend(
            text.split('\n')
                .filter(|line| !line.is_empty())
                .map(|line| (stream, line)),
        );
    }
    lines.sort_by(|a, b| {
        let left = a.1.chars().take(30).collect::<String>();
        let right = b.1.chars().take(30).collect::<String>();
        left.cmp(&right).then(a.0.cmp(&b.0))
    });
    lines
        .into_iter()
        .map(|(_, line)| line)
        .collect::<Vec<_>>()
        .join("\n")
}

impl LocalCommands for SystemCommands {
    fn run(&self, file: &str, args: &[String]) -> ServiceResult<String> {
        let executable = absolute_executable(file)?;
        let mut command = Command::new(executable);
        hide_console(&mut command);
        command
            .args(args)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, _) in std::env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("DOCKER_")
            {
                command.env_remove(key);
            }
        }
        let mut child = command.spawn()?;
        let stdout = child.stdout.take().map(read_limited);
        let stderr = child.stderr.take().map(read_limited);
        let succeeded = wait_with_timeout(&mut child)?;
        let collect = |handle: Option<thread::JoinHandle<Vec<u8>>>| -> String {
            handle
                .and_then(|h| h.join().ok())
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .unwrap_or_default()
        };
        let out = collect(stdout);
        let err = collect(stderr);
        if !succeeded {
            return Err(ServiceError::new("Local command failed"));
        }
        if args.get(2).map(String::as_str) != Some("logs") || err.is_empty() {
            return Ok(out);
        }
        Ok(merge_log_streams(&out, &err))
    }

    fn follow(
        &self,
        file: &str,
        args: &[String],
        stop: &AtomicBool,
        line: &mut dyn FnMut(String),
    ) -> ServiceResult<()> {
        let executable = absolute_executable(file)?;
        let mut command = Command::new(executable);
        hide_console(&mut command);
        command
            .args(args)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, _) in std::env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("DOCKER_")
            {
                command.env_remove(key);
            }
        }
        let mut child = command.spawn()?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (sender, receiver) = mpsc::channel();
        if let Some(pipe) = stdout {
            let sender = sender.clone();
            thread::spawn(move || stream_lines(pipe, sender));
        }
        if let Some(pipe) = stderr {
            let sender = sender.clone();
            thread::spawn(move || stream_lines(pipe, sender));
        }
        drop(sender);
        follow_lines(&mut child, &receiver, stop, line)
    }
}

fn stream_lines(pipe: impl Read + Send + 'static, sender: mpsc::Sender<String>) {
    for item in BufReader::new(pipe).lines() {
        match item {
            Ok(text) => {
                if sender.send(text).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

fn follow_lines(
    child: &mut Child,
    receiver: &mpsc::Receiver<String>,
    stop: &AtomicBool,
    line: &mut dyn FnMut(String),
) -> ServiceResult<()> {
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(());
        }
        if let Ok(text) = receiver.recv_timeout(Duration::from_millis(30)) {
            line(text);
        }
        if child.try_wait()?.is_some() {
            while let Ok(text) = receiver.try_recv() {
                line(text);
            }
            return Ok(());
        }
    }
}

/// Keeps a console window from flashing up when the window app starts a console tool.
fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}
