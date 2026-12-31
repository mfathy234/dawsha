//! Starts a language server as a child process, shell-free with fixed arguments, and runs short tools to completion.

use crate::spec::ServerSpec;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STDERR_TAIL_BYTES: usize = 4096;
const POLL: Duration = Duration::from_millis(10);

/// The streams of a started server, how to kill it, and the tail of its stderr.
pub struct Transport {
    pub pid: Option<u32>,
    /// What the server writes (our input).
    pub input: Box<dyn Read + Send>,
    /// What we write to the server.
    pub output: Box<dyn Write + Send>,
    /// Ends the server's process tree; the input then ends.
    pub kill: Box<dyn FnOnce() + Send>,
    pub stderr: Arc<Mutex<String>>,
}

/// Starts servers. Tests put a fake server behind this; the app uses ProcessLauncher.
pub trait Launcher: Send + Sync {
    fn launch(&self, spec: &ServerSpec) -> Result<Transport, String>;
}

/// Starts real language server processes.
pub struct ProcessLauncher;

fn is_script_shim(command: &str) -> bool {
    Path::new(command)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

/// Characters that cmd.exe would read as syntax; a script shim never gets an argument that holds one.
fn has_shell_syntax(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch,
            '"' | '&' | '|' | '<' | '>' | '^' | '%' | '!' | '\r' | '\n' | '\0'
        )
    })
}

fn check_shim(spec: &ServerSpec) -> Result<(), String> {
    let unsafe_arg = spec.args.iter().any(|arg| has_shell_syntax(arg))
        || has_shell_syntax(&spec.cwd.to_string_lossy());
    if unsafe_arg {
        return Err(format!("{} is a script shim, and a folder or argument with shell characters cannot be passed to it safely.", spec.label));
    }
    Ok(())
}

fn kill_tree(pid: u32, child: &Mutex<Child>) {
    if cfg!(windows) {
        let mut command = Command::new("taskkill");
        command
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        let _ = command.status();
    }
    #[cfg(unix)]
    let _ = dawsha_winsafe::end_tree(pid);
    if let Ok(mut process) = child.lock() {
        let _ = process.kill();
        let _ = process.wait();
    }
}

fn keep_tail(stderr: &mut impl Read, tail: &Mutex<String>) {
    let mut chunk = [0u8; 1024];
    while let Ok(read) = stderr.read(&mut chunk) {
        if read == 0 {
            break;
        }
        let mut text = tail.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        text.push_str(&String::from_utf8_lossy(&chunk[..read]));
        if text.len() > STDERR_TAIL_BYTES {
            let cut = text.len() - STDERR_TAIL_BYTES;
            let boundary = (cut..=text.len())
                .find(|index| text.is_char_boundary(*index))
                .unwrap_or(text.len());
            text.drain(..boundary);
        }
    }
}

impl Launcher for ProcessLauncher {
    fn launch(&self, spec: &ServerSpec) -> Result<Transport, String> {
        let shim = cfg!(windows) && is_script_shim(&spec.command);
        if shim {
            check_shim(spec)?;
        }
        let mut command = Command::new(&spec.command);
        command
            .args(&spec.args)
            .current_dir(&spec.cwd)
            .envs(spec.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        let mut child = command
            .spawn()
            .map_err(|_| format!("Could not start {}.", spec.label))?;
        let pid = child.id();
        let input = child
            .stdout
            .take()
            .ok_or_else(|| format!("Could not read from {}.", spec.label))?;
        let output = child
            .stdin
            .take()
            .ok_or_else(|| format!("Could not write to {}.", spec.label))?;
        let stderr_pipe = child.stderr.take();
        let stderr = Arc::new(Mutex::new(String::new()));
        if let Some(mut pipe) = stderr_pipe {
            let tail = Arc::clone(&stderr);
            thread::spawn(move || keep_tail(&mut pipe, &tail));
        }
        let child = Arc::new(Mutex::new(child));
        Ok(Transport {
            pid: Some(pid),
            input: Box::new(input),
            output: Box::new(output),
            kill: Box::new(move || kill_tree(pid, &child)),
            stderr,
        })
    }
}

/// The result of a short tool run to completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub ok: bool,
    pub stdout: String,
    /// The first line of stderr when it failed, or a timeout message.
    pub error: String,
}

/// Runs a tool shell-free with fixed arguments and waits at most `timeout`; a tool that runs longer is killed.
/// Runs a short tool and waits up to the timeout, returning its output.
pub fn run_tool(command: &Path, args: &[&str], timeout: Duration) -> ToolOutput {
    let mut process = Command::new(command);
    process
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    process.creation_flags(CREATE_NO_WINDOW);
    let Ok(mut child) = process.spawn() else {
        return ToolOutput {
            ok: false,
            stdout: String::new(),
            error: "Could not start the command.".to_string(),
        };
    };
    let out_reader = child.stdout.take().map(|mut pipe| {
        thread::spawn(move || {
            let mut text = String::new();
            let _ = pipe.read_to_string(&mut text);
            text
        })
    });
    let err_reader = child.stderr.take().map(|mut pipe| {
        thread::spawn(move || {
            let mut text = String::new();
            let _ = pipe.read_to_string(&mut text);
            text
        })
    });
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
    let stdout = out_reader
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default();
    let stderr = err_reader
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default();
    match status {
        Some(status) if status.success() => ToolOutput {
            ok: true,
            stdout,
            error: String::new(),
        },
        Some(_) => ToolOutput {
            ok: false,
            stdout,
            error: stderr
                .lines()
                .next()
                .unwrap_or("The command failed.")
                .trim()
                .to_string(),
        },
        None => ToolOutput {
            ok: false,
            stdout,
            error: "The command timed out.".to_string(),
        },
    }
}
