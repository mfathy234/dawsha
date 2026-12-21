//! Finds an executable on PATH (and in extra folders) the way Windows and the Electron code do, and the user's home folder.

use std::env;
use std::path::{Path, PathBuf};

/// The user's home folder: USERPROFILE first, then HOME.
pub fn home_dir() -> Option<PathBuf> {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn is_file(path: &Path) -> bool {
    path.metadata().map(|meta| meta.is_file()).unwrap_or(false)
}

/// The full path of `command` when it is a file, or the first match on PATH or in `extra_dirs`.
/// A bare name on Windows also tries the PATHEXT extensions when it has none.
pub fn resolve_executable(command: &str, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    let direct = Path::new(command);
    if direct.is_absolute() || command.contains(['\\', '/']) {
        return is_file(direct).then(|| direct.to_path_buf());
    }
    let extensions: Vec<String> = if cfg!(windows) && Path::new(command).extension().is_none() {
        env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_string())
            .split(';')
            .filter(|ext| !ext.is_empty())
            .map(str::to_string)
            .collect()
    } else {
        vec![String::new()]
    };
    let path_dirs = env::var_os("PATH")
        .map(|value| env::split_paths(&value).collect::<Vec<_>>())
        .unwrap_or_default();
    path_dirs
        .iter()
        .chain(extra_dirs.iter())
        .flat_map(|dir| {
            extensions
                .iter()
                .map(move |ext| dir.join(format!("{command}{ext}")))
        })
        .find(|candidate| is_file(candidate))
}

/// An executable on PATH by its bare name: `name.exe` on Windows, then `name.cmd`.
pub fn executable_on_path(name: &str, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    if cfg!(windows) {
        resolve_executable(&format!("{name}.exe"), extra_dirs)
            .or_else(|| resolve_executable(&format!("{name}.cmd"), extra_dirs))
    } else {
        resolve_executable(name, extra_dirs)
    }
}
