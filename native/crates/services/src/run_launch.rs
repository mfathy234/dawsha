//! Turns a run command into a launch: finds the executable, avoids cmd for .cmd shims, and kills a whole process tree (main/runCommands/processes.ts).

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{ServiceError, ServiceResult};
use crate::run_commands::RunCommand;

const TREE_TIMEOUT: Duration = Duration::from_secs(5);
const SETTLE: Duration = Duration::from_secs(1);
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// What to spawn: a program and its arguments, or a shell that runs `file` as one command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub file: String,
    pub args: Vec<String>,
    pub shell: Option<String>,
}

/// The executable suffixes tried on Windows for a bare name: PATHEXT, or the Node default.
fn executable_suffixes(name: &str) -> Vec<String> {
    if !cfg!(windows) || Path::new(name).extension().is_some() {
        return vec![String::new()];
    }
    env::var("PATHEXT")
        .unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_string())
        .split(';')
        .filter(|suffix| !suffix.is_empty())
        .map(str::to_string)
        .collect()
}

/// Finds an executable: an explicit path as given, otherwise the first PATH entry holding the name.
pub fn resolve_executable(name: &str) -> Option<PathBuf> {
    if Path::new(name).is_absolute() || name.contains(['\\', '/']) {
        let direct = PathBuf::from(name);
        return direct.is_file().then_some(direct);
    }
    let path = env::var_os("PATH").unwrap_or_default();
    let suffixes = executable_suffixes(name);
    env::split_paths(&path)
        .flat_map(|dir| {
            suffixes
                .iter()
                .map(move |suffix| dir.join(format!("{name}{suffix}")))
        })
        .find(|candidate| candidate.is_file())
}

fn shell_for_platform() -> String {
    if cfg!(windows) {
        env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".to_string())
    } else {
        env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string())
    }
}

fn node_program() -> ServiceResult<PathBuf> {
    resolve_executable("node").ok_or_else(|| ServiceError::new("node is not installed or is unavailable on PATH. Install Node.js or save an explicit custom command."))
}

/// The npm, pnpm or yarn entry script behind a Windows .cmd shim, so the shim never needs cmd.exe.
fn shim_script(executable: &str, shim_dir: &Path) -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = match executable {
        "npm" => vec![shim_dir.join("node_modules/npm/bin/npm-cli.js")],
        "pnpm" => vec![
            shim_dir.join("node_modules/pnpm/bin/pnpm.cjs"),
            shim_dir.join("node_modules/pnpm/bin/pnpm.js"),
        ],
        "yarn" => vec![
            shim_dir.join("node_modules/yarn/bin/yarn.js"),
            shim_dir.join("../lib/cli.js"),
        ],
        _ => Vec::new(),
    };
    candidates.into_iter().find(|path| path.is_file())
}

/// Chooses how to launch a run command. Shell commands run through the platform shell; detected ones run directly.
pub fn prepare_run_command(command: &RunCommand) -> ServiceResult<LaunchSpec> {
    if let Some(shell_command) = &command.shell_command {
        return Ok(LaunchSpec {
            file: shell_command.clone(),
            args: Vec::new(),
            shell: Some(shell_for_platform()),
        });
    }
    let (Some(executable), Some(args)) = (&command.executable, &command.args) else {
        return Err(ServiceError::new(
            "Run command is unavailable. Detect commands again.",
        ));
    };
    let file = resolve_executable(executable).ok_or_else(|| {
        ServiceError::new(format!(
            "{executable} is not installed or is unavailable on PATH. Edit the command or install the tool yourself."
        ))
    })?;
    let is_shim = file
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"));
    if !cfg!(windows) || !is_shim {
        return Ok(LaunchSpec {
            file: file.to_string_lossy().into_owned(),
            args: args.clone(),
            shell: None,
        });
    }
    let shim_dir = file.parent().unwrap_or_else(|| Path::new("."));
    let script = shim_script(executable, shim_dir).ok_or_else(|| {
        ServiceError::new(format!(
            "Cannot launch this {executable} shim safely. Save an explicit custom shell command or use a native installation."
        ))
    })?;
    let mut script_args = vec![script.to_string_lossy().into_owned()];
    script_args.extend(args.iter().cloned());
    Ok(LaunchSpec {
        file: node_program()?.to_string_lossy().into_owned(),
        args: script_args,
        shell: None,
    })
}

/// The command to spawn for a launch: the shell with `/d /s /c` (Windows) or `-c` (Unix) around the command line.
pub fn launch_command(spec: &LaunchSpec, cwd: &Path) -> Command {
    let mut command = match &spec.shell {
        Some(shell) => {
            let mut built = Command::new(shell);
            if cfg!(windows) {
                use std::os::windows::process::CommandExt;
                built.raw_arg(format!("/d /s /c \"{}\"", spec.file));
            } else {
                built.arg("-c").arg(&spec.file);
            }
            built
        }
        None => {
            let mut built = Command::new(&spec.file);
            built.args(&spec.args);
            built
        }
    };
    command
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    apply_platform_flags(&mut command);
    command
}

#[cfg(windows)]
fn apply_platform_flags(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn apply_platform_flags(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

/// Stops a process and everything it started. Returns once the tree is gone or the attempt has failed.
pub fn kill_run_tree(pid: u32) -> ServiceResult<()> {
    if pid == 0 {
        return Err(ServiceError::new("Run has no process to stop."));
    }
    if cfg!(windows) {
        kill_windows_tree(pid)
    } else {
        kill_unix_tree(pid)
    }
}

fn kill_windows_tree(pid: u32) -> ServiceResult<()> {
    let root = env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let taskkill = PathBuf::from(root).join("System32").join("taskkill.exe");
    let mut command = Command::new(taskkill);
    command
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    apply_platform_flags(&mut command);
    let mut child = command.spawn()?;
    let deadline = Instant::now() + TREE_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(ServiceError::new("Could not stop the run process tree."))
            };
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            return Err(ServiceError::new(
                "Stopping the run process tree timed out.",
            ));
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn kill_unix_tree(pid: u32) -> ServiceResult<()> {
    let group = format!("-{pid}");
    let sent = Command::new("kill")
        .args(["-KILL", "--", &group])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
        || Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    if !sent {
        return Ok(());
    }
    let deadline = Instant::now() + SETTLE;
    while process_present(pid) {
        if Instant::now() > deadline {
            return Err(ServiceError::new("Could not stop the run process tree."));
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

fn process_present(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
