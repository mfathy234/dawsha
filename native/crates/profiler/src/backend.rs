//! What the profiler asks of the machine: the dotnet CLI, its diagnostics tools and the running processes. The real backend runs the tools; tests inject fakes.

use crate::model::{ProfilerProcess, ProfilerToolName, PROFILER_TOOLS};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::LazyLock;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::pattern::{is_match, Pattern};

/// The release of the .NET diagnostics tools Dawsha installs; tools are never taken at whatever is newest.
pub const PROFILER_TOOL_VERSION: &str = "9.0.661903";
const TOOL_TAIL: usize = 4000;
const TRACE_STOP: Duration = Duration::from_secs(120);
const QUICK: Duration = Duration::from_secs(8);
const INSTALL: Duration = Duration::from_secs(180);
const GCDUMP: Duration = Duration::from_secs(120);
const REPORT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(20);
const PROCESS_LIMIT: usize = 100;

/// The arguments that install one tool at the pinned version.
pub fn install_args(tool: ProfilerToolName) -> Vec<String> {
    [
        "tool",
        "install",
        "-g",
        tool.as_str(),
        "--version",
        PROFILER_TOOL_VERSION,
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Whether the dotnet CLI and each tool are there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfilerDetect {
    pub dotnet: bool,
    pub tools: Vec<(ProfilerToolName, bool)>,
}

/// A tool started in the background. `exit_state` is `None` while it runs, and `Some(error)` once it has exited.
pub trait RunningTool: Send {
    /// Asks the tool to finish and write its file, and waits for it.
    fn stop(&mut self) -> Result<(), String>;
    /// Ends it without caring for the file.
    fn kill(&mut self);
    /// Whether it has exited, and with what error when it failed.
    fn exit_state(&mut self) -> Option<Option<String>>;
}

/// Everything the profiler asks of the machine.
pub trait ProfilerBackend: Send + Sync {
    fn detect(&self) -> ProfilerDetect;
    fn install(&self, tool: ProfilerToolName) -> Result<(), String>;
    fn processes(&self) -> Result<Vec<ProfilerProcess>, String>;
    fn start_counters(&self, pid: u32, file: &Path) -> Result<Box<dyn RunningTool>, String>;
    fn start_record(&self, pid: u32, file: &Path) -> Result<Box<dyn RunningTool>, String>;
    fn gcdump(&self, pid: u32, file: &Path) -> Result<(), String>;
    fn report(&self, file: &Path) -> Result<String, String>;
}

/// A process row as the machine's process table and dev port scan see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessRow {
    pub pid: u32,
    pub name: String,
    pub command: String,
    pub run: Option<String>,
    pub port: Option<u16>,
}

static DOTNET_NAME: Pattern = LazyLock::new(|| Regex::new(r"(?i)^dotnet(\.exe)?$").ok());
static BUILT_APP: Pattern =
    LazyLock::new(|| Regex::new(r"(?i)[\\/]bin[\\/](?:Debug|Release)[\\/]net\d+\.\d+").ok());
static DOTNET_COMMAND: Pattern =
    LazyLock::new(|| Regex::new(r#"(?i)^(?:"[^"]*[\\/]|[^\s"]*[\\/])?dotnet(?:\.exe)?"?\s+"#).ok());

/// Whether a command line starts the dotnet CLI or runs a built .NET app.
pub fn is_dotnet_command(command: &str) -> bool {
    is_match(&BUILT_APP, command) || is_match(&DOTNET_COMMAND, command)
}

/// The .NET processes out of a process table: built apps, the dotnet CLI, and anything a run started. Ours is left out.
pub fn dotnet_processes(rows: &[ProcessRow], own_pid: u32) -> Vec<ProfilerProcess> {
    let mut out: Vec<ProfilerProcess> = rows
        .iter()
        .filter(|row| {
            let wanted = is_match(&DOTNET_NAME, &row.name)
                || is_dotnet_command(&row.command)
                || row.run.is_some();
            wanted && row.pid != own_pid
        })
        .map(|row| ProfilerProcess {
            pid: row.pid,
            name: row
                .name
                .strip_suffix(".exe")
                .or_else(|| row.name.strip_suffix(".EXE"))
                .unwrap_or(&row.name)
                .to_owned(),
            command: row.command.clone(),
            run: row.run.clone(),
            port: row.port,
        })
        .collect();
    out.sort_by(|a, b| {
        b.run
            .is_some()
            .cmp(&a.run.is_some())
            .then(a.name.cmp(&b.name))
    });
    out.truncate(PROCESS_LIMIT);
    out
}

fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Runs a program to completion, giving up (and abandoning it) past `limit`. Returns its success and both outputs.
fn run_with_limit(
    program: &str,
    args: &[String],
    limit: Duration,
) -> Result<(bool, String, String), String> {
    let program = program.to_owned();
    let args = args.to_vec();
    let (sender, receiver) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut command = Command::new(&program);
        hidden(&mut command).args(&args);
        let _ = sender.send(command.output());
    });
    match receiver.recv_timeout(limit) {
        Ok(Ok(output)) => Ok((
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err("The command took too long.".to_owned()),
    }
}

/// The first three lines of a message, joined in one line.
fn short(text: &str) -> String {
    text.trim().lines().take(3).collect::<Vec<_>>().join(" ")
}

/// Where a tool runs from: the override folder, then the user's global tools folder, then the bare name.
pub fn tool_file(name: &str, override_dir: Option<&Path>, home: Option<&Path>) -> String {
    let file_name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    if let Some(dir) = override_dir {
        let candidate = dir.join(&file_name);
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    if let Some(home) = home {
        let local = home.join(".dotnet").join("tools").join(&file_name);
        if local.is_file() {
            return local.to_string_lossy().into_owned();
        }
    }
    name.to_owned()
}

/// The user's home folder: USERPROFILE, falling back to HOME.
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// Ends a child and everything it started.
fn kill_tree(child: &mut Child) {
    let pid = child.id();
    if cfg!(windows) {
        let mut killer = Command::new("taskkill");
        let _ = hidden(&mut killer)
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(unix)]
    let _ = dawsha_winsafe::end_tree(pid);
    let _ = child.kill();
}

/// Reads a child's output into a shared tail of its last characters.
fn capture_tail(child: &mut Child) -> Arc<Mutex<String>> {
    let tail = Arc::new(Mutex::new(String::new()));
    if let Some(stdout) = child.stdout.take() {
        spawn_reader(stdout, Arc::clone(&tail));
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_reader(stderr, Arc::clone(&tail));
    }
    tail
}

fn spawn_reader(mut pipe: impl std::io::Read + Send + 'static, tail: Arc<Mutex<String>>) {
    thread::spawn(move || {
        let mut buffer = [0u8; 1024];
        while let Ok(read) = pipe.read(&mut buffer) {
            if read == 0 {
                break;
            }
            let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
            if let Ok(mut current) = tail.lock() {
                current.push_str(&text);
                let chars: Vec<char> = current.chars().collect();
                if chars.len() > TOOL_TAIL {
                    *current = chars[chars.len() - TOOL_TAIL..].iter().collect();
                }
            }
        }
    });
}

fn exit_error(code: Option<i32>, tail: &Mutex<String>) -> String {
    let text = tail.lock().map(|text| text.clone()).unwrap_or_default();
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let last = lines[lines.len().saturating_sub(3)..].join(" ");
    if last.is_empty() {
        format!(
            "exited with code {}",
            code.map_or("null".to_owned(), |c| c.to_string())
        )
    } else {
        last
    }
}

/// A tool that runs until it is killed.
struct Launched {
    child: Child,
    tail: Arc<Mutex<String>>,
}

impl RunningTool for Launched {
    fn stop(&mut self) -> Result<(), String> {
        kill_tree(&mut self.child);
        let _ = self.child.wait();
        Ok(())
    }

    fn kill(&mut self) {
        kill_tree(&mut self.child);
    }

    fn exit_state(&mut self) -> Option<Option<String>> {
        match self.child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) if status.success() => Some(None),
            Ok(Some(status)) => Some(Some(exit_error(status.code(), &self.tail))),
            Err(error) => Some(Some(error.to_string())),
        }
    }
}

/// `dotnet-trace`: it writes its file when it reads Enter, so Stop sends one. The raw file goes once the export exists.
struct Traced {
    child: Child,
    tail: Arc<Mutex<String>>,
    raw: PathBuf,
}

impl RunningTool for Traced {
    fn stop(&mut self) -> Result<(), String> {
        use std::io::Write;
        if let Some(stdin) = self.child.stdin.as_mut() {
            let _ = stdin.write_all(b"\n");
            let _ = stdin.flush();
        }
        let started = Instant::now();
        let finished = loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                break Some(status);
            }
            if started.elapsed() >= TRACE_STOP {
                break None;
            }
            thread::sleep(POLL);
        };
        let _ = std::fs::remove_file(&self.raw);
        match finished {
            None => {
                kill_tree(&mut self.child);
                Err("dotnet-trace did not finish in time.".to_owned())
            }
            Some(status) if status.success() => Ok(()),
            Some(status) => Err(exit_error(status.code(), &self.tail)),
        }
    }

    fn kill(&mut self) {
        kill_tree(&mut self.child);
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.raw);
    }

    fn exit_state(&mut self) -> Option<Option<String>> {
        match self.child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) if status.success() => Some(None),
            Ok(Some(status)) => Some(Some(exit_error(status.code(), &self.tail))),
            Err(error) => Some(Some(error.to_string())),
        }
    }
}

fn spawn_tool(program: &str, args: &[String]) -> Result<Child, String> {
    let mut command = Command::new(program);
    hidden(&mut command)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.spawn().map_err(|error| error.to_string())
}

/// The backend that runs the real dotnet CLI and its tools.
pub struct RealBackend {
    processes: Arc<dyn Fn() -> Result<Vec<ProcessRow>, String> + Send + Sync>,
    own_pid: u32,
    override_dir: Option<PathBuf>,
}

impl RealBackend {
    /// A backend that reads the process table through `processes`. `DAWSHA_PROFILER_TOOLS` may name a folder of tools to use first.
    pub fn new(
        processes: Arc<dyn Fn() -> Result<Vec<ProcessRow>, String> + Send + Sync>,
        own_pid: u32,
    ) -> Self {
        let override_dir = std::env::var_os("DAWSHA_PROFILER_TOOLS").map(PathBuf::from);
        Self {
            processes,
            own_pid,
            override_dir,
        }
    }

    fn tool(&self, name: &str) -> String {
        tool_file(name, self.override_dir.as_deref(), home_dir().as_deref())
    }
}

impl ProfilerBackend for RealBackend {
    fn detect(&self) -> ProfilerDetect {
        let dotnet =
            run_with_limit("dotnet", &["--version".to_owned()], QUICK).is_ok_and(|(ok, _, _)| ok);
        let tools = PROFILER_TOOLS
            .into_iter()
            .map(|tool| {
                let works = dotnet
                    && run_with_limit(&self.tool(tool.as_str()), &["--version".to_owned()], QUICK)
                        .is_ok_and(|(ok, _, _)| ok);
                (tool, works)
            })
            .collect();
        ProfilerDetect { dotnet, tools }
    }

    fn install(&self, tool: ProfilerToolName) -> Result<(), String> {
        match run_with_limit("dotnet", &install_args(tool), INSTALL) {
            Ok((true, _, _)) => Ok(()),
            Ok((false, stdout, stderr))
                if format!("{stdout}{stderr}")
                    .to_lowercase()
                    .contains("already installed") =>
            {
                Ok(())
            }
            Ok((false, stdout, stderr)) => {
                Err(short(if stderr.is_empty() { &stdout } else { &stderr }))
            }
            Err(error) => Err(error),
        }
    }

    fn processes(&self) -> Result<Vec<ProfilerProcess>, String> {
        let rows = (self.processes)()?;
        Ok(dotnet_processes(&rows, self.own_pid))
    }

    fn start_counters(&self, pid: u32, file: &Path) -> Result<Box<dyn RunningTool>, String> {
        let output = file.with_extension("");
        let args = [
            "collect".to_owned(),
            "--process-id".to_owned(),
            pid.to_string(),
            "--format".to_owned(),
            "json".to_owned(),
            "--output".to_owned(),
            output.to_string_lossy().into_owned(),
            "--refresh-interval".to_owned(),
            "1".to_owned(),
            "--counters".to_owned(),
            "System.Runtime".to_owned(),
        ];
        let mut child = spawn_tool(&self.tool("dotnet-counters"), &args)?;
        let tail = capture_tail(&mut child);
        Ok(Box::new(Launched { child, tail }))
    }

    fn start_record(&self, pid: u32, file: &Path) -> Result<Box<dyn RunningTool>, String> {
        let raw = PathBuf::from(file.to_string_lossy().replace(".speedscope.json", ""));
        let args = [
            "collect".to_owned(),
            "--process-id".to_owned(),
            pid.to_string(),
            "--format".to_owned(),
            "speedscope".to_owned(),
            "--output".to_owned(),
            raw.to_string_lossy().into_owned(),
            "--profile".to_owned(),
            "dotnet-sampled-thread-time".to_owned(),
        ];
        let mut child = spawn_tool(&self.tool("dotnet-trace"), &args)?;
        let tail = capture_tail(&mut child);
        Ok(Box::new(Traced { child, tail, raw }))
    }

    fn gcdump(&self, pid: u32, file: &Path) -> Result<(), String> {
        let args = [
            "collect".to_owned(),
            "--process-id".to_owned(),
            pid.to_string(),
            "--output".to_owned(),
            file.to_string_lossy().into_owned(),
        ];
        match run_with_limit(&self.tool("dotnet-gcdump"), &args, GCDUMP) {
            Ok((true, _, _)) => Ok(()),
            Ok((false, stdout, stderr)) => {
                Err(short(if stdout.is_empty() { &stderr } else { &stdout }))
            }
            Err(error) => Err(error),
        }
    }

    fn report(&self, file: &Path) -> Result<String, String> {
        let args = ["report".to_owned(), file.to_string_lossy().into_owned()];
        match run_with_limit(&self.tool("dotnet-gcdump"), &args, REPORT) {
            Ok((true, stdout, _)) => Ok(stdout),
            Ok((false, stdout, stderr)) => {
                Err(short(if stderr.is_empty() { &stdout } else { &stderr }))
            }
            Err(error) => Err(error),
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};

    #[test]
    fn a_tool_ends_with_what_it_started() {
        let script = "sleep 60 & echo started; wait";
        let args = ["-c".to_owned(), script.to_owned()];
        let mut child = spawn_tool("/bin/sh", &args).expect("start a tool");
        let mut output = BufReader::new(child.stdout.take().expect("its output"));
        let mut line = String::new();
        output.read_line(&mut line).expect("it started");
        let started = Instant::now();
        kill_tree(&mut child);
        // The sleep holds the output open for as long as it runs.
        output.read_to_string(&mut line).expect("the output ends");
        assert!(started.elapsed().as_secs() < 30);
        let _ = child.wait();
    }
}
