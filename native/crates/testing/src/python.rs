//! Picks the Python interpreter a test run starts: `python` on Windows, `python3` elsewhere when it is on the path.

use std::path::Path;

/// The interpreter name for a platform. `has_python3` says whether `python3` is on the path.
pub fn python_for(windows: bool, has_python3: bool) -> &'static str {
    if windows || !has_python3 {
        "python"
    } else {
        "python3"
    }
}

/// Whether `name` is an executable file in one of the folders of `path_var`.
pub fn on_path(name: &str, path_var: &str, extensions: &[&str]) -> bool {
    std::env::split_paths(path_var).any(|dir| {
        extensions
            .iter()
            .any(|extension| is_executable(&dir.join(format!("{name}{extension}"))))
    })
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    executable_bits(&meta)
}

#[cfg(unix)]
fn executable_bits(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn executable_bits(_meta: &std::fs::Metadata) -> bool {
    true
}

/// The interpreter for this machine, looked up once from the real path.
pub fn resolve_python() -> String {
    let windows = cfg!(windows);
    let path_var = std::env::var("PATH").unwrap_or_default();
    let extensions: Vec<String> = if windows {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_owned())
            .split(';')
            .map(str::to_owned)
            .collect()
    } else {
        vec![String::new()]
    };
    let refs: Vec<&str> = extensions.iter().map(String::as_str).collect();
    python_for(windows, on_path("python3", &path_var, &refs)).to_owned()
}
