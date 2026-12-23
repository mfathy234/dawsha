use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// A command-line program the list asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    Codex,
    Agy,
    /// LM Studio's command line.
    Lms,
}

/// What to start: a full path, and the words that come before the tool's own arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub program: String,
    pub before: Vec<String>,
}

/// How programs are found on this PC, and the home folder they run in.
pub struct Search<'a> {
    pub home: PathBuf,
    pub locate: &'a dyn Fn(Tool) -> Option<Program>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    Late,
    Failed,
}

/// Runs the program without a window or input and returns what it printed, up to `most` bytes.
pub(crate) fn output(
    program: &Program,
    args: &[&str],
    home: &std::path::Path,
    limit: Duration,
    most: u64,
) -> Result<String, Failure> {
    let deadline = Instant::now() + limit;
    let mut command = Command::new(&program.program);
    command
        .args(&program.before)
        .args(args)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|_| Failure::Failed)?;
    let stdout = child.stdout.take().ok_or(Failure::Failed)?;
    let (send, receive) = mpsc::channel();
    // Not joined: a grandchild can hold the pipe open after the program is stopped.
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = stdout.take(most + 1).read_to_end(&mut bytes);
        let _ = send.send(read.map(|_| bytes));
    });
    let result = match receive.recv_timeout(limit) {
        Ok(Ok(bytes)) if bytes.len() as u64 <= most => loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => {
                    break Ok(String::from_utf8_lossy(&bytes).into_owned())
                }
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
                Ok(None) => break Err(Failure::Late),
                _ => break Err(Failure::Failed),
            }
        },
        Ok(_) => Err(Failure::Failed),
        Err(_) => Err(Failure::Late),
    };
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}
