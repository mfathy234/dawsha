//! Runs a project's checks one after another for a session, reports each step, and stops them on request.

use crate::checks::{
    failure_counts, failure_excerpt, CheckResult, CheckRunUpdate, CheckStatus, OUTPUT_KEEP,
};
use crate::process::{hide_window, kill_tree};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const CHECK_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const POLL: Duration = Duration::from_millis(50);
static RUN_COUNTER: AtomicU64 = AtomicU64::new(0);

/// How a check starts: a shell line, or a program with its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    Shell { command: String },
    Program { file: String, args: Vec<String> },
}

/// One check of a run, already resolved to a working folder and a launch line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedCheck {
    pub command_id: String,
    pub display: String,
    pub cwd: PathBuf,
    /// The error text when the command cannot be launched at all; the check then reports as failed.
    pub launch: Result<Launch, String>,
}

/// Receives every progress snapshot a run produces.
pub type Publish = Arc<dyn Fn(CheckRunUpdate) + Send + Sync>;

struct ActiveRun {
    run_id: String,
    stopped: AtomicBool,
    pid: Mutex<Option<u32>>,
}

struct Shared {
    publish: Publish,
    active: Mutex<HashMap<String, Arc<ActiveRun>>>,
}

/// Runs checks in order per session; starting a new run for a session stops the one before it.
pub struct TurnChecksRunner {
    shared: Arc<Shared>,
}

fn blank(check: &PlannedCheck) -> CheckResult {
    CheckResult {
        command_id: check.command_id.clone(),
        display: check.display.clone(),
        status: CheckStatus::Queued,
        exit_code: None,
        seconds: 0.0,
        counts: String::new(),
        excerpt: String::new(),
        output: String::new(),
    }
}

fn emit(shared: &Shared, session_id: &str, run: &ActiveRun, results: &[CheckResult], done: bool) {
    if run.stopped.load(Ordering::SeqCst) {
        return;
    }
    (shared.publish)(CheckRunUpdate {
        run_id: run.run_id.clone(),
        session_id: session_id.to_string(),
        results: results.to_vec(),
        done,
    });
}

fn build(launch: &Launch, cwd: &PathBuf) -> Command {
    let mut command = match launch {
        Launch::Shell { command: line } => shell_command(line),
        Launch::Program { file, args } => {
            let mut plain = Command::new(file);
            plain.args(args);
            plain
        }
    };
    command
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_window(&mut command);
    command
}

#[cfg(windows)]
fn shell_command(line: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let shell = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".to_string());
    let mut command = Command::new(shell);
    command.raw_arg(format!("/d /s /c \"{line}\""));
    command
}

#[cfg(not(windows))]
fn shell_command(line: &str) -> Command {
    let mut command = Command::new("sh");
    command.arg("-c").arg(line);
    command
}

fn read_into(
    mut pipe: impl Read + Send + 'static,
    sink: Arc<Mutex<String>>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        let mut pending: Vec<u8> = Vec::new();
        while let Ok(read) = pipe.read(&mut chunk) {
            if read == 0 {
                break;
            }
            pending.extend_from_slice(&chunk[..read]);
            let text = take_valid_prefix(&mut pending);
            if let Ok(mut out) = sink.lock() {
                out.push_str(&text);
                trim_front(&mut out, OUTPUT_KEEP * 2);
            }
        }
        if let Ok(mut out) = sink.lock() {
            out.push_str(&String::from_utf8_lossy(&pending));
        }
    })
}

/// Takes the longest prefix of `pending` that is whole UTF-8 text, leaving an incomplete tail for the next chunk.
fn take_valid_prefix(pending: &mut Vec<u8>) -> String {
    match std::str::from_utf8(pending) {
        Ok(text) => {
            let owned = text.to_string();
            pending.clear();
            owned
        }
        Err(error) => {
            let cut = match error.error_len() {
                Some(bad) => error.valid_up_to() + bad,
                None => error.valid_up_to(),
            };
            let owned = String::from_utf8_lossy(&pending[..cut]).into_owned();
            pending.drain(..cut);
            owned
        }
    }
}

fn trim_front(text: &mut String, keep: usize) {
    let extra = text.chars().count().saturating_sub(keep);
    if extra == 0 {
        return;
    }
    let cut = text
        .char_indices()
        .nth(extra)
        .map_or(text.len(), |(index, _)| index);
    text.drain(..cut);
}

fn finished(
    check: &PlannedCheck,
    exit_code: Option<i32>,
    seconds: f64,
    output: &str,
) -> CheckResult {
    let text = tail(output);
    let passed = exit_code == Some(0);
    CheckResult {
        status: if passed {
            CheckStatus::Passed
        } else {
            CheckStatus::Failed
        },
        exit_code,
        seconds,
        counts: if passed {
            String::new()
        } else {
            failure_counts(&text)
        },
        excerpt: if passed {
            String::new()
        } else {
            failure_excerpt(&text)
        },
        output: text,
        ..blank(check)
    }
}

fn tail(text: &str) -> String {
    let extra = text.chars().count().saturating_sub(OUTPUT_KEEP);
    text.chars().skip(extra).collect()
}

impl TurnChecksRunner {
    /// A runner that reports through `publish`.
    pub fn new(publish: Publish) -> Self {
        Self {
            shared: Arc::new(Shared {
                publish,
                active: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// Starts the checks for a session, replacing its earlier run, and returns the new run id.
    /// The caller resolves each command to its folder and launch line first.
    pub fn start(&self, session_id: &str, planned: Vec<PlannedCheck>) -> Result<String, String> {
        if planned.is_empty() {
            return Err("None of the chosen commands is available in this folder.".to_string());
        }
        self.stop(session_id);
        let counter = RUN_COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let run = Arc::new(ActiveRun {
            run_id: format!("{session_id}-{nanos}-{counter}"),
            stopped: AtomicBool::new(false),
            pid: Mutex::new(None),
        });
        let results: Vec<CheckResult> = planned.iter().map(blank).collect();
        if let Ok(mut active) = self.shared.active.lock() {
            active.insert(session_id.to_string(), Arc::clone(&run));
        }
        emit(&self.shared, session_id, &run, &results, false);
        let run_id = run.run_id.clone();
        let shared = Arc::clone(&self.shared);
        let session = session_id.to_string();
        thread::spawn(move || sequence(&shared, &session, &run, &planned, results));
        Ok(run_id)
    }

    /// Stops a session's run: the running check is killed and no more start.
    pub fn stop(&self, session_id: &str) {
        let removed = self
            .shared
            .active
            .lock()
            .ok()
            .and_then(|mut active| active.remove(session_id));
        let Some(run) = removed else {
            return;
        };
        run.stopped.store(true, Ordering::SeqCst);
        let pid = run.pid.lock().ok().and_then(|pid| *pid);
        if let Some(pid) = pid {
            let _ = kill_tree(pid);
        }
    }

    /// Stops every run.
    pub fn dispose(&self) {
        let sessions: Vec<String> = self
            .shared
            .active
            .lock()
            .map(|active| active.keys().cloned().collect())
            .unwrap_or_default();
        for session in sessions {
            self.stop(&session);
        }
    }
}

fn sequence(
    shared: &Shared,
    session_id: &str,
    run: &Arc<ActiveRun>,
    planned: &[PlannedCheck],
    mut results: Vec<CheckResult>,
) {
    for (index, check) in planned.iter().enumerate() {
        if run.stopped.load(Ordering::SeqCst) {
            break;
        }
        results[index].status = CheckStatus::Running;
        emit(shared, session_id, run, &results, false);
        results[index] = run_one(run, check);
        emit(
            shared,
            session_id,
            run,
            &results,
            index == planned.len() - 1,
        );
    }
    if let Ok(mut active) = shared.active.lock() {
        if active
            .get(session_id)
            .is_some_and(|current| Arc::ptr_eq(current, run))
        {
            active.remove(session_id);
        }
    }
}

fn run_one(run: &ActiveRun, check: &PlannedCheck) -> CheckResult {
    let started = Instant::now();
    let launch = match &check.launch {
        Ok(launch) => launch,
        Err(message) => return finished(check, None, 0.0, &format!("Could not run: {message}\n")),
    };
    let mut child = match build(launch, &check.cwd).spawn() {
        Ok(child) => child,
        Err(error) => {
            return finished(
                check,
                None,
                started.elapsed().as_secs_f64(),
                &format!("Could not run: {error}\n"),
            )
        }
    };
    if let Ok(mut pid) = run.pid.lock() {
        *pid = Some(child.id());
    }
    let sink = Arc::new(Mutex::new(String::new()));
    let mut readers = Vec::new();
    if let Some(pipe) = child.stdout.take() {
        readers.push(read_into(pipe, Arc::clone(&sink)));
    }
    if let Some(pipe) = child.stderr.take() {
        readers.push(read_into(pipe, Arc::clone(&sink)));
    }
    let outcome = wait_for(&mut child, started);
    if let Ok(mut pid) = run.pid.lock() {
        *pid = None;
    }
    let seconds = started.elapsed().as_secs_f64();
    let (code, note) = match outcome {
        Some(code) => {
            readers.into_iter().for_each(|reader| {
                let _ = reader.join();
            });
            (code, String::new())
        }
        None => (None, "\nStopped after 10 minutes.\n".to_string()),
    };
    let output = sink.lock().map(|text| text.clone()).unwrap_or_default();
    finished(check, code, seconds, &format!("{output}{note}"))
}

/// Waits for the child to exit; past the limit it is killed. Returns the exit code, or None when it was killed.
fn wait_for(child: &mut Child, started: Instant) -> Option<Option<i32>> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.code()),
            Ok(None) if started.elapsed() < CHECK_TIMEOUT => thread::sleep(POLL),
            Ok(None) => {
                let _ = kill_tree(child.id());
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Err(_) => return Some(None),
        }
    }
}
