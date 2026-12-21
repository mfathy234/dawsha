//! Runs a project's outdated check and its updates one command at a time, keeps the last good check of each project, and refuses a second run on the same project (main/depsService.ts DepsService).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use crate::deps_outdated::{
    check_command, display_command, manager_id, npm_outdated_error, parse_outdated,
    requirement_names, update_commands, DepsCommand, DepsManager, OutdatedPackage, UpdateTarget,
};
use crate::deps_scan::detect_projects_in;
use crate::patterns::matches;
use crate::patterns::ERROR_WORD_IGNORE_CASE_RE;

/// The most output kept for one update, in bytes.
pub const MAX_STREAMED: usize = 400_000;
/// The message when a project is already being checked or updated.
pub const BUSY: &str = "This project is already being checked or updated.";
/// The message when a project is no longer in the folder.
pub const GONE: &str = "That project is no longer in this folder. Scan again.";

/// What a runner reports for one command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunOutcome {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub error: Option<String>,
}

/// The longest an outdated check may run.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(120);
/// The longest a .NET outdated check may run.
pub const DOTNET_CHECK_TIMEOUT: Duration = Duration::from_secs(300);
/// The longest a package update command may run.
pub const UPDATE_TIMEOUT: Duration = Duration::from_secs(900);

/// How long a command may run: checks get two minutes (five for .NET), updates fifteen, as Electron's runner sets them.
pub fn timeout_for(command: &DepsCommand) -> Duration {
    let args: Vec<&str> = command.args.iter().map(String::as_str).collect();
    let checking = args.first() == Some(&"outdated")
        || args
            .iter()
            .any(|arg| *arg == "--outdated" || *arg == "--outdated=true")
        || (args.contains(&"list") && args.contains(&"pip"));
    match (checking, command.program) {
        (false, _) => UPDATE_TIMEOUT,
        (true, "dotnet") => DOTNET_CHECK_TIMEOUT,
        (true, _) => CHECK_TIMEOUT,
    }
}

/// Runs one command in a folder, handing each chunk of output to `on_data`; the run is ended once `timeout` has passed.
pub trait DepsRunner {
    /// Runs `command` in `cwd`, ending it after `timeout`.
    fn run(
        &self,
        command: &DepsCommand,
        cwd: &Path,
        timeout: Duration,
        on_data: &mut dyn FnMut(&str),
    ) -> RunOutcome;
}

/// The packages a check found, and when it ran (epoch milliseconds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedPackages {
    pub packages: Vec<OutdatedPackage>,
    pub checked_at: i64,
}

/// Removes a project from the active set when the check or update ends, however it ends.
struct ActiveGuard<'a> {
    active: &'a Mutex<HashSet<String>>,
    key: String,
}

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        lock(self.active).remove(&self.key);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The last line of a text that has content, trimmed.
fn last_line(text: &str) -> String {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// The dependency checks and updates, with the last check of each project kept in memory.
pub struct DepsService {
    active: Mutex<HashSet<String>>,
    cache: Mutex<HashMap<String, CheckedPackages>>,
    now: fn() -> i64,
}

impl DepsService {
    /// Creates a service that stamps checks with `now`.
    pub fn new(now: fn() -> i64) -> Self {
        Self {
            active: Mutex::new(HashSet::new()),
            cache: Mutex::new(HashMap::new()),
            now,
        }
    }

    /// The last successful check of a project in a folder, if any.
    pub fn cached(&self, root: &Path, project_id: &str) -> Option<CheckedPackages> {
        lock(&self.cache).get(&key_of(root, project_id)).cloned()
    }

    fn begin(&self, key: &str) -> Result<ActiveGuard<'_>, String> {
        let mut active = lock(&self.active);
        if !active.insert(key.to_string()) {
            return Err(BUSY.to_string());
        }
        Ok(ActiveGuard {
            active: &self.active,
            key: key.to_string(),
        })
    }

    /// Runs the manager's outdated command for one project and reads its report. Nothing is cached when it fails.
    pub fn check(
        &self,
        root: &Path,
        project_id: &str,
        runner: &dyn DepsRunner,
    ) -> Result<CheckedPackages, String> {
        let key = key_of(root, project_id);
        let _guard = self.begin(&key)?;
        let project = detect_projects_in(root)
            .into_iter()
            .find(|entry| entry.id == project_id)
            .ok_or_else(|| GONE.to_string())?;
        let cwd = if project.manager == DepsManager::Dotnet {
            root.to_path_buf()
        } else {
            root.join(&project.dir)
        };
        let command = check_command(project.manager, &project.file);
        let run = runner.run(&command, &cwd, timeout_for(&command), &mut |_| {});
        if let Some(error) = run.error {
            return Err(error);
        }
        let json = matches!(
            project.manager,
            DepsManager::Npm | DepsManager::Pnpm | DepsManager::Yarn
        );
        if json && project.manager != DepsManager::Yarn {
            if let Some(problem) = npm_outdated_error(&run.stdout) {
                return Err(problem);
            }
        }
        if run.code != Some(0) && !(json && run.code == Some(1)) {
            let fallback = format!(
                "{} exited with code {}.",
                manager_id(project.manager),
                code_text(run.code)
            );
            let line = last_line(&run.stderr);
            let line = if line.is_empty() {
                last_line(&run.stdout)
            } else {
                line
            };
            return Err(if line.is_empty() { fallback } else { line });
        }
        let requirements =
            if project.manager == DepsManager::Pip && project.file.ends_with("requirements.txt") {
                Some(requirement_names(
                    &fs::read_to_string(root.join(&project.file)).unwrap_or_default(),
                ))
            } else {
                None
            };
        let packages = parse_outdated(project.manager, &run.stdout, requirements.as_ref());
        if project.manager == DepsManager::Dotnet && packages.is_empty() {
            if let Some(warning) = run
                .stdout
                .lines()
                .find(|line| matches(&ERROR_WORD_IGNORE_CASE_RE, line))
            {
                return Err(warning.trim().to_string());
            }
        }
        let result = CheckedPackages {
            packages,
            checked_at: (self.now)(),
        };
        lock(&self.cache).insert(key, result.clone());
        Ok(result)
    }

    /// Runs the update commands for the chosen packages, one after another, streaming their output. Returns the commands as shown, or the first failure.
    pub fn update(
        &self,
        root: &Path,
        project_id: &str,
        targets: &[UpdateTarget],
        runner: &dyn DepsRunner,
        on_output: &mut dyn FnMut(&str),
    ) -> Result<Vec<String>, String> {
        let key = key_of(root, project_id);
        let _guard = self.begin(&key)?;
        let project = detect_projects_in(root)
            .into_iter()
            .find(|entry| entry.id == project_id)
            .ok_or_else(|| GONE.to_string())?;
        let commands = update_commands(project.manager, &project.file, targets)
            .map_err(|error| error.to_string())?;
        if commands.is_empty() {
            return Err("Choose at least one package.".to_string());
        }
        let cwd = if project.manager == DepsManager::Dotnet {
            root.to_path_buf()
        } else {
            root.join(&project.dir)
        };
        let mut streamed = 0usize;
        let mut send = |text: &str| {
            if streamed >= MAX_STREAMED {
                return;
            }
            let part = cut_at(text, MAX_STREAMED - streamed);
            streamed += part.len();
            let suffix = if streamed >= MAX_STREAMED {
                "\n[output cut]\n"
            } else {
                ""
            };
            on_output(&format!("{part}{suffix}"));
        };
        for command in &commands {
            send(&format!("$ {}\n", display_command(command)));
            let run = runner.run(command, &cwd, timeout_for(command), &mut send);
            if run.error.is_some() || run.code != Some(0) {
                return Err(run
                    .error
                    .unwrap_or_else(|| format!("Exited with code {}.", code_text(run.code))));
            }
        }
        lock(&self.cache).remove(&key);
        Ok(commands.iter().map(display_command).collect())
    }
}

fn key_of(root: &Path, project_id: &str) -> String {
    format!("{}\0{project_id}", root.to_string_lossy())
}

fn code_text(code: Option<i32>) -> String {
    code.map_or_else(|| "null".to_string(), |value| value.to_string())
}

/// The longest prefix of `text` of at most `max` bytes that ends on a character boundary.
fn cut_at(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
