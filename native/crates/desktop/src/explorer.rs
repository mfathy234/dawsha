//! Windows Explorer selection with explicit quoting for paths containing spaces.

use std::path::Path;
use std::process::Command;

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
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("open");
        if select {
            command.arg("-R");
        }
        command.arg(resolved);
        start_command(command)
    }
    #[cfg(not(target_os = "macos"))]
    {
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
        start_command(command)
    }
}

/// Starts a detached command and reports only whether the operating system accepted the start.
pub fn start_command(mut command: Command) -> Result<(), String> {
    command.spawn().map(|_child| ()).map_err(|error| {
        format!(
            "Could not open {}: {error}",
            crate::system_words::on("Explorer", "Finder")
        )
    })
}

#[cfg(not(target_os = "macos"))]
fn plain_path(path: &str) -> String {
    if let Some(unc) = path.strip_prefix("\\\\?\\UNC\\") {
        return format!("\\\\{unc}");
    }
    path.strip_prefix("\\\\?\\").unwrap_or(path).to_string()
}
