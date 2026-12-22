//! Windows Explorer selection with explicit quoting for paths containing spaces.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const PROCESS_TIMEOUT: Duration = Duration::from_secs(5);

/// Builds Explorer's `/select,` argument with the target path quoted inside the option.
pub fn select_argument(path: &str) -> String {
    format!("/select,\"{path}\"")
}

/// Opens Explorer and selects a canonical target path, with a bounded process lifetime.
pub fn select(path: &Path) -> Result<(), String> {
    run_target(path, true)
}

/// Opens a canonical target with Explorer and waits briefly for it to accept the request.
pub fn open(path: &Path) -> Result<(), String> {
    run_target(path, false)
}

fn run_target(path: &Path, select: bool) -> Result<(), String> {
    let resolved = path
        .canonicalize()
        .map_err(|error| format!("Could not find the item to reveal: {error}"))?;
    let plain = plain_path(&resolved.to_string_lossy());
    let argument = if select {
        select_argument(&plain)
    } else {
        format!("\"{plain}\"")
    };
    let mut command = Command::new("explorer.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW).raw_arg(argument);
    }
    #[cfg(not(windows))]
    command.arg(argument);
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not open Explorer: {error}"))?;
    let deadline = Instant::now() + PROCESS_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err("Explorer could not select the requested item.".into()),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                return Err("Explorer did not respond in time.".into());
            }
            Err(error) => return Err(format!("Could not check Explorer: {error}")),
        }
    }
}

fn plain_path(path: &str) -> String {
    if let Some(unc) = path.strip_prefix("\\\\?\\UNC\\") {
        return format!("\\\\{unc}");
    }
    path.strip_prefix("\\\\?\\").unwrap_or(path).to_string()
}
