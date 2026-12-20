//! Child process helpers shared by the checks runner and git: hidden windows and tree kills.

use std::io;
use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Keeps a spawned console program from opening a window on Windows.
pub fn hide_window(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Stops a process and everything it started, by pid.
pub fn kill_tree(pid: u32) -> io::Result<()> {
    let status = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let taskkill = format!("{root}\\System32\\taskkill.exe");
        hide_window(Command::new(taskkill).args(["/PID", &pid.to_string(), "/T", "/F"]))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?
    } else {
        Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .status()?
    };
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("Could not stop the run process tree."))
    }
}
