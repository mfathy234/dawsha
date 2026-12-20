//! The setup command run in a new worktree: one script per run, so a failed stack stops the rest and the script is removed afterwards.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

/// The program and arguments that run a setup command, with the temporary folder that holds its script on Windows.
#[derive(Debug)]
pub struct SetupCommand {
    pub file: String,
    pub args: Vec<String>,
    directory: Option<PathBuf>,
}

impl SetupCommand {
    /// The temporary script, while the command is still alive.
    pub fn script(&self) -> Option<&str> {
        self.args
            .last()
            .map(String::as_str)
            .filter(|_| self.directory.is_some())
    }
}

impl Drop for SetupCommand {
    fn drop(&mut self) {
        if let Some(directory) = self.directory.take() {
            let _ = fs::remove_file(directory.join("setup.cmd"));
            let _ = fs::remove_dir(&directory);
        }
    }
}

fn unique_directory() -> io::Result<PathBuf> {
    let base = std::env::temp_dir();
    let process = std::process::id();
    loop {
        let serial = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let directory = base.join(format!("dawsha-worktree-setup-{process}-{serial}"));
        match fs::create_dir(&directory) {
            Ok(()) => return Ok(directory),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

/// The batch body: each command runs from the worktree root and any failure stops the script at once.
fn batch_body(command: &str) -> Vec<String> {
    let mut continued = false;
    let mut body = Vec::new();
    for line in command
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
    {
        if !continued {
            body.push("cd /d \"%DAWSHA_WORKTREE_SETUP_ROOT%\"".to_string());
            body.push("if errorlevel 1 exit /b 1".to_string());
        }
        continued = line.trim_end().ends_with('^');
        body.push(line.to_string());
        if !continued {
            body.push("if errorlevel 1 exit /b 1".to_string());
        }
    }
    body
}

fn batch_script(command: &str) -> String {
    let mut lines = vec![
        "@echo off".to_string(),
        "setlocal".to_string(),
        "set \"DAWSHA_WORKTREE_SETUP_ROOT=%CD%\"".to_string(),
    ];
    lines.extend(batch_body(command));
    lines.push("exit /b 0".to_string());
    lines.push(String::new());
    lines.join("\r\n")
}

/// Builds the command that runs a setup script. Commands are owner-authored settings, so they never travel as shell arguments on Windows.
pub fn create_setup_command(command: &str) -> Result<SetupCommand, String> {
    if !cfg!(windows) {
        let lines: Vec<&str> = command
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        let script = std::iter::once("set -e".to_string())
            .chain(lines.iter().map(|line| format!("( {line}\n)")))
            .collect::<Vec<_>>()
            .join("\n");
        return Ok(SetupCommand {
            file: "sh".to_string(),
            args: vec!["-c".to_string(), script],
            directory: None,
        });
    }
    let directory = unique_directory().map_err(|error| error.to_string())?;
    let script_path = directory.join("setup.cmd");
    if let Err(error) = write_script(&script_path, &batch_script(command)) {
        let _ = fs::remove_dir(&directory);
        return Err(error.to_string());
    }
    Ok(SetupCommand {
        file: std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".to_string()),
        args: vec![
            "/d".to_string(),
            "/q".to_string(),
            "/c".to_string(),
            script_path.to_string_lossy().into_owned(),
        ],
        directory: Some(directory),
    })
}

fn write_script(path: &Path, text: &str) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(text.as_bytes())
}
