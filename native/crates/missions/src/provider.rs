//! Worker CLI arguments and the environment a worker runs with: only the variables the installed, signed-in CLI needs.

use crate::model::Worker;
use crate::workers::model_fits;

/// The error a worker CLI raises when its provider is out of quota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotaError;

const ENV_NAMES: [&str; 17] = [
    "PATH",
    "HOME",
    "USER",
    "USERPROFILE",
    "USERNAME",
    "APPDATA",
    "LOCALAPPDATA",
    "SystemRoot",
    "LANG",
    "LC_ALL",
    "TEMP",
    "TMP",
    "TMPDIR",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    "CODEX_HOME",
    "CLAUDE_CONFIG_DIR",
];

/// The arguments for a worker's CLI in print mode. The model must be one the provider accepts.
pub fn worker_args(worker: &Worker) -> Result<Vec<String>, String> {
    let model = worker.model.clone().unwrap_or_default();
    if !model.is_empty() && (!model_fits(&worker.provider, &model) || !model_chars_ok(&model)) {
        return Err("Invalid mission model.".into());
    }
    let choice: Vec<String> = if model.is_empty() {
        vec![]
    } else {
        vec!["--model".into(), model]
    };
    let words = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    match worker.provider.as_str() {
        "claude" => Ok([
            words(&[
                "--print",
                "--safe-mode",
                "--strict-mcp-config",
                "--tools",
                "",
                "--disable-slash-commands",
                "--no-session-persistence",
                "--output-format",
                "text",
            ]),
            choice,
        ]
        .concat()),
        "agy" => Ok([
            words(&[
                "--output-format",
                "text",
                "--mode",
                "plan",
                "--sandbox",
                "--disable-slash-commands",
                "--no-server",
            ]),
            choice,
        ]
        .concat()),
        "codex" => Ok([
            words(&[
                "exec",
                "--skip-git-repo-check",
                "--ignore-user-config",
                "--ephemeral",
                "--sandbox",
                "read-only",
                "--disable",
                "shell_tool",
                "--disable",
                "unified_exec",
                "--disable",
                "apps",
                "--disable",
                "hooks",
                "--disable",
                "multi_agent",
                "--disable",
                "multi_agent_v2",
                "-c",
                "web_search=\"disabled\"",
                "-c",
                "forced_login_method=\"chatgpt\"",
            ]),
            choice,
            words(&["-"]),
        ]
        .concat()),
        _ => Err("Unsupported worker.".into()),
    }
}

fn model_chars_ok(model: &str) -> bool {
    let mut chars = model.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// The environment a worker and its git commands run with, read through `lookup` (the process environment in production).
/// Secrets, shell init and project settings are never forwarded. `codex_home` is where the Codex CLI keeps its state.
pub fn worker_environment(
    lookup: &dyn Fn(&str) -> Option<String>,
    codex_home: &str,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = ENV_NAMES
        .iter()
        .filter_map(|name| {
            lookup(name)
                .filter(|v| !v.is_empty())
                .map(|v| (name.to_string(), v))
        })
        .filter(|(name, _)| name != "CODEX_HOME")
        .collect();
    env.push(("CODEX_HOME".into(), codex_home.to_string()));
    if let Some(claude) = lookup("DAWSHA_CLAUDE_HOME").filter(|v| !v.is_empty()) {
        env.retain(|(name, _)| name != "CLAUDE_CONFIG_DIR");
        env.push(("CLAUDE_CONFIG_DIR".into(), claude));
    }
    env
}

/// What a worker call can end with: an answer, or quota exhaustion, or any other failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    Quota,
    Failed(String),
}

/// Sends one prompt to a worker and returns its answer. The runner is written against this trait so tests can supply fakes.
pub trait WorkerCall: Send + Sync {
    fn call(
        &self,
        worker: &Worker,
        prompt: &str,
        cwd: &std::path::Path,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<String, CallError>;
}

/// Stops a worker or check process and everything it started.
pub fn kill_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    let _ = dawsha_winsafe::end_tree(child.id());
    if cfg!(windows) {
        let _ = std::process::Command::new("taskkill")
            .args(["/pid", &child.id().to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    let _ = child.kill();
}

/// Longest a worker CLI may run before it is stopped.
pub const WORKER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15 * 60);
const REPLY_CHARS: usize = 300_000;
const DIAGNOSTIC_CHARS: usize = 4096;

fn quota_text(text: &str) -> bool {
    static CELL: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    CELL.get_or_init(|| {
        regex::Regex::new(r"(?i)quota exceeded|rate.limit|usage limit|out of extra usage|too many requests|limit reached")
            .expect("static pattern compiles")
    })
    .is_match(text)
}

/// Runs one worker process: `stdin` is written to it when given, its output is returned when it exits cleanly, and a quota message in its output is reported as quota.
pub fn run_cli(
    program: &std::path::Path,
    args: &[String],
    env: &[(String, String)],
    cwd: &std::path::Path,
    stdin: Option<&str>,
    cancel: &std::sync::atomic::AtomicBool,
    timeout: std::time::Duration,
) -> Result<String, CallError> {
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;
    let stopped_word = || CallError::Failed("Stopped worker.".into());
    let mut command = std::process::Command::new(program);
    command
        .args(args)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .current_dir(cwd)
        .stdin(if stdin.is_some() {
            std::process::Stdio::piped()
        } else {
            std::process::Stdio::null()
        })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|_| stopped_word())?;
    let input = stdin.map(str::to_string);
    let writer = child.stdin.take().map(|mut pipe| {
        std::thread::spawn(move || {
            if let Some(text) = input {
                let _ = pipe.write_all(text.as_bytes());
            }
        })
    });
    let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let output = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let diagnostics = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let (out_stop, out_sink) = (stopped.clone(), output.clone());
    let out_reader = std::thread::spawn(move || {
        let Some(mut pipe) = out_pipe else { return };
        let mut chunk = [0u8; 4096];
        while let Ok(n) = pipe.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let text = String::from_utf8_lossy(&chunk[..n]).into_owned();
            let mut sink = out_sink.lock().unwrap_or_else(|e| e.into_inner());
            sink.push_str(&text);
            if sink.chars().count() > REPLY_CHARS {
                out_stop.store(true, Ordering::SeqCst);
                break;
            }
        }
    });
    let err_sink = diagnostics.clone();
    let err_reader = std::thread::spawn(move || {
        let Some(mut pipe) = err_pipe else { return };
        let mut chunk = [0u8; 4096];
        while let Ok(n) = pipe.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let text = String::from_utf8_lossy(&chunk[..n]).into_owned();
            let mut sink = err_sink.lock().unwrap_or_else(|e| e.into_inner());
            sink.push_str(&text);
            let keep = sink.chars().count().saturating_sub(DIAGNOSTIC_CHARS);
            *sink = sink.chars().skip(keep).collect();
        }
    });
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                let halt = cancel.load(Ordering::SeqCst)
                    || stopped.load(Ordering::SeqCst)
                    || started.elapsed() >= timeout;
                if halt {
                    stopped.store(true, Ordering::SeqCst);
                    kill_tree(&mut child);
                    break child.wait().ok();
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(_) => break None,
        }
    };
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    let _ = out_reader.join();
    let _ = err_reader.join();
    let text = output.lock().map(|s| s.clone()).unwrap_or_default();
    let diag = diagnostics.lock().map(|s| s.clone()).unwrap_or_default();
    if stopped.load(Ordering::SeqCst) || cancel.load(Ordering::SeqCst) {
        return Err(stopped_word());
    }
    match status {
        Some(status) if status.success() => Ok(text),
        _ if quota_text(&format!("{diag}{text}")) => Err(CallError::Quota),
        _ => Err(CallError::Failed("Worker did not complete.".into())),
    }
}

/// Calls the worker CLIs installed on this computer. `locate` finds the executable for a worker; `codex_home` is where the Codex CLI keeps its state.
pub type Locator = Box<dyn Fn(&Worker) -> Result<std::path::PathBuf, String> + Send + Sync>;
pub type Lookup = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub struct CliWorkers {
    pub locate: Locator,
    pub codex_home: String,
    pub lookup: Lookup,
}

impl WorkerCall for CliWorkers {
    fn call(
        &self,
        worker: &Worker,
        prompt: &str,
        cwd: &std::path::Path,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<String, CallError> {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(CallError::Failed("Stopped worker.".into()));
        }
        if worker.provider == "agy" && crate::limits::js_len(prompt) > 30_000 {
            return Err(CallError::Failed(
                "This task is too long for the Antigravity worker.".into(),
            ));
        }
        let program = (self.locate)(worker).map_err(CallError::Failed)?;
        let mut args = worker_args(worker).map_err(CallError::Failed)?;
        let stdin = if worker.provider == "agy" {
            args.splice(0..0, ["--print".to_string(), prompt.to_string()]);
            None
        } else {
            Some(prompt)
        };
        let env = worker_environment(&*self.lookup, &self.codex_home);
        run_cli(&program, &args, &env, cwd, stdin, cancel, WORKER_TIMEOUT)
    }
}
