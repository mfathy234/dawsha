//! Process work of the run service: starting apps, reading their output, Hot Reload lines, builds and the target path.

use std::io::{self, Read};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};

use dawsha_services::run_commands::RunCommand;
use dawsha_services::run_launch::{launch_command, prepare_run_command, LaunchSpec};
use dawsha_services::utf8_stream::Utf8Stream;
use serde_json::Value;

use super::apps::{apps_event, ExitSignal};
use super::Inner;
use crate::model::{AppStatus, BuildProblem, DebugEvent, OutputCategory, Severity};
use crate::run_parsers::{parse_build_problems, strip_ansi, WatchTracker};

/// A started child process, as the run service sees it.
pub trait RunChild: Send {
    /// The process id, when the platform gives one.
    fn pid(&self) -> Option<u32>;
    /// The child's standard output.
    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>>;
    /// The child's standard error.
    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>>;
    /// Waits for the child to exit and returns its code.
    fn wait(&mut self) -> Option<i32>;
}

/// Starts child processes from a launch description.
pub trait Spawner: Send + Sync {
    /// Starts `spec` in `cwd` with `env` added to the environment.
    fn spawn(
        &self,
        spec: &LaunchSpec,
        cwd: &Path,
        env: &[(String, String)],
    ) -> io::Result<Box<dyn RunChild>>;
}

/// Starts real processes through the services crate's launch rules (no shell unless the command asks for one).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemSpawner;

struct SystemChild(std::process::Child);

impl RunChild for SystemChild {
    fn pid(&self) -> Option<u32> {
        Some(self.0.id())
    }

    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        self.0
            .stdout
            .take()
            .map(|stream| Box::new(stream) as Box<dyn Read + Send>)
    }

    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
        self.0
            .stderr
            .take()
            .map(|stream| Box::new(stream) as Box<dyn Read + Send>)
    }

    fn wait(&mut self) -> Option<i32> {
        self.0.wait().ok().and_then(|status| status.code())
    }
}

impl Spawner for SystemSpawner {
    fn spawn(
        &self,
        spec: &LaunchSpec,
        cwd: &Path,
        env: &[(String, String)],
    ) -> io::Result<Box<dyn RunChild>> {
        let mut command = launch_command(spec, cwd);
        command.envs(env.iter().map(|(key, value)| (key, value)));
        Ok(Box::new(SystemChild(command.spawn()?)))
    }
}

/// The wall clock in milliseconds.
pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| i64::try_from(time.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// A build or launch command for the services' launch rules.
pub(crate) fn command_for(
    id: &str,
    name: &str,
    cwd: &str,
    source: &str,
    display: &str,
    executable: &str,
    args: Vec<String>,
) -> RunCommand {
    RunCommand {
        framework: None,
        id: id.to_string(),
        name: name.to_string(),
        cwd: cwd.to_string(),
        source: source.to_string(),
        display: display.to_string(),
        executable: Some(executable.to_string()),
        args: Some(args),
        shell_command: None,
    }
}

/// Starts the process of an app and wires its output to the app record. The record's exit is set when the process ends.
pub(crate) fn spawn_app(
    inner: &Arc<Inner>,
    id: &str,
    spec: &LaunchSpec,
    cwd: &Path,
    env: &[(String, String)],
    watch: bool,
) -> io::Result<()> {
    let mut child = inner.deps.spawner.spawn(spec, cwd, env)?;
    let pid = child.pid();
    inner.find(id, |rec, _| rec.pid = pid);
    let tracker = Arc::new(Mutex::new(WatchTracker::new(id)));
    let mut readers = Vec::new();
    if let Some(stdout) = child.take_stdout() {
        readers.push(pump(
            Arc::clone(inner),
            id.to_string(),
            stdout,
            OutputCategory::Stdout,
            watch.then(|| Arc::clone(&tracker)),
        ));
    }
    if let Some(stderr) = child.take_stderr() {
        readers.push(pump(
            Arc::clone(inner),
            id.to_string(),
            stderr,
            OutputCategory::Stderr,
            watch.then(|| Arc::clone(&tracker)),
        ));
    }
    let owner = Arc::clone(inner);
    let app_id = id.to_string();
    thread::spawn(move || {
        let code = child.wait();
        for reader in readers {
            let _ = reader.join();
        }
        owner.find(&app_id, |rec, events| {
            let status = if rec.app.status == AppStatus::Stopping || code == Some(0) {
                AppStatus::Exited
            } else {
                AppStatus::Failed
            };
            rec.finish(status, code);
            events.push(apps_event(&[]));
        });
        owner.publish();
    });
    Ok(())
}

/// Reads a stream in the background: decodes UTF-8, records output, and feeds Hot Reload lines when watching.
fn pump(
    inner: Arc<Inner>,
    id: String,
    mut stream: Box<dyn Read + Send>,
    category: OutputCategory,
    tracker: Option<Arc<Mutex<WatchTracker>>>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut decoder = Utf8Stream::new();
        let mut pending = String::new();
        let mut buffer = [0u8; 4096];
        loop {
            let read = match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            let text = decoder.push(&buffer[..read]);
            record(&inner, &id, &text, category, tracker.as_ref(), &mut pending);
        }
        let rest = decoder.finish();
        record(&inner, &id, &rest, category, tracker.as_ref(), &mut pending);
    })
}

fn record(
    inner: &Arc<Inner>,
    id: &str,
    text: &str,
    category: OutputCategory,
    tracker: Option<&Arc<Mutex<WatchTracker>>>,
    pending: &mut String,
) {
    if text.is_empty() {
        return;
    }
    inner.find(id, |rec, events| {
        rec.append(text, category, events);
    });
    let Some(tracker) = tracker else { return };
    pending.push_str(text);
    let mut lines: Vec<String> = pending
        .split('\n')
        .map(|line| line.trim_end_matches('\r').to_string())
        .collect();
    let tail = lines.pop().unwrap_or_default();
    *pending = tail;
    for line in lines {
        let event = tracker
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .feed(&line, now_ms());
        let releases = {
            let cleaned = strip_ansi(&line);
            ["started", "now listening", "hot reload", "applied"]
                .iter()
                .any(|word| cleaned.to_lowercase().contains(word))
        };
        inner.find(id, |rec, events| {
            if let Some(event) = event {
                events.push(DebugEvent::Hot(event));
            }
            if releases && rec.lane.is_some() {
                rec.lane = None;
                if rec.app.status == AppStatus::Building {
                    rec.set_status(AppStatus::Running, None);
                    events.push(apps_event(&[]));
                }
            }
        });
    }
}

/// Runs `dotnet build` for a project under the checkout's build lane. Returns the problems; an empty list means success.
pub(crate) fn run_build(
    inner: &Arc<Inner>,
    id: &str,
    project: &str,
    root: &Path,
) -> Vec<BuildProblem> {
    let root_text = root.to_string_lossy().to_string();
    let args = vec![
        "build".into(),
        project.into(),
        "--nologo".into(),
        "-v:minimal".into(),
        "-consoleLoggerParameters:NoSummary".into(),
    ];
    let command = command_for(
        "build",
        "build",
        ".",
        project,
        "dotnet build",
        "dotnet",
        args,
    );
    let spec = match prepare_run_command(&command) {
        Ok(spec) => spec,
        Err(error) => return vec![failure(project, error.message())],
    };
    let mut child = match inner.deps.spawner.spawn(&spec, root, &[]) {
        Ok(child) => child,
        Err(error) => return vec![failure(project, &error.to_string())],
    };
    let output = Arc::new(Mutex::new(String::new()));
    let mut readers = Vec::new();
    for stream in [child.take_stdout(), child.take_stderr()]
        .into_iter()
        .flatten()
    {
        readers.push(collect(
            Arc::clone(inner),
            id.to_string(),
            stream,
            Arc::clone(&output),
        ));
    }
    let code = child.wait();
    for reader in readers {
        let _ = reader.join();
    }
    let text = output.lock().map(|guard| guard.clone()).unwrap_or_default();
    let problems = parse_build_problems(&text, &root_text);
    let errors = problems
        .iter()
        .any(|problem| problem.severity == Severity::Error);
    (inner.deps.emit)(DebugEvent::Build {
        app_id: id.to_string(),
        problems: problems.clone(),
    });
    if code == Some(0) {
        return if errors { problems } else { Vec::new() };
    }
    let stopped = inner.find(id, |rec, _| rec.cancelled).unwrap_or(false);
    let message = if stopped {
        "The build was stopped.".to_string()
    } else {
        format!(
            "The build failed (exit code {}).",
            code.map(|c| c.to_string())
                .unwrap_or_else(|| "none".to_string())
        )
    };
    if errors {
        problems
    } else {
        let mut all = problems;
        all.push(BuildProblem {
            file: project.to_string(),
            line: 1,
            column: 1,
            severity: Severity::Error,
            code: "BUILD".to_string(),
            message,
        });
        all
    }
}

fn failure(project: &str, message: &str) -> BuildProblem {
    BuildProblem {
        file: project.to_string(),
        line: 1,
        column: 1,
        severity: Severity::Error,
        code: "DAWSHA".to_string(),
        message: message.to_string(),
    }
}

fn collect(
    inner: Arc<Inner>,
    id: String,
    mut stream: Box<dyn Read + Send>,
    output: Arc<Mutex<String>>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut decoder = Utf8Stream::new();
        let mut buffer = [0u8; 4096];
        loop {
            let read = match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            let text = decoder.push(&buffer[..read]);
            append_text(&inner, &id, &output, &text);
        }
        let rest = decoder.finish();
        append_text(&inner, &id, &output, &rest);
    })
}

fn append_text(inner: &Arc<Inner>, id: &str, output: &Mutex<String>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Ok(mut all) = output.lock() {
        all.push_str(text);
    }
    inner.find(id, |rec, events| {
        rec.append(text, OutputCategory::Stdout, events)
    });
}

/// The output assembly of a project, from `dotnet msbuild -getProperty:TargetPath`.
pub(crate) fn target_path(inner: &Arc<Inner>, project: &str, root: &Path) -> Option<String> {
    let args = vec![
        "msbuild".into(),
        project.into(),
        "-getProperty:TargetPath".into(),
        "-nologo".into(),
    ];
    let command = command_for("tp", "tp", ".", project, "dotnet msbuild", "dotnet", args);
    let spec = prepare_run_command(&command).ok()?;
    let mut child = inner.deps.spawner.spawn(&spec, root, &[]).ok()?;
    let mut output = String::new();
    if let Some(mut stream) = child.take_stdout() {
        let _ = stream.read_to_string(&mut output);
    }
    let code = child.wait();
    if code != Some(0) {
        return None;
    }
    let text = output.trim();
    if text.starts_with('{') {
        let json: Value = serde_json::from_str(text).ok()?;
        return json
            .get("Properties")
            .and_then(|props| props.get("TargetPath"))
            .and_then(Value::as_str)
            .map(str::to_string);
    }
    text.lines()
        .last()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
}

/// The exit signal of an app, for waiting on it.
pub(crate) fn exit_signal(inner: &Arc<Inner>, id: &str) -> Option<Arc<ExitSignal>> {
    inner.find(id, |rec, _| Arc::clone(&rec.exited))
}
