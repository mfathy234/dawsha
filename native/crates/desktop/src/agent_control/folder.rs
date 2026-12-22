//! The folder a started agent works in. It must exist and sit inside the caller's own folder or a known project, with links
//! resolved, so an agent cannot point a new agent at the rest of the disk. Reads the disk: call it off the window's thread.

use std::path::{Path, PathBuf};

fn real_folder(path: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    real.is_dir().then_some(real)
}

fn plain(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else {
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
    }
}

/// The plain resolved folder to start in, or why it is refused.
pub fn check_start_folder(
    requested: Option<&str>,
    from_cwd: &str,
    caller_cwd: &str,
    project_folders: &[String],
) -> Result<String, String> {
    let Some(requested) = requested else {
        return match real_folder(Path::new(caller_cwd)) {
            Some(real) => Ok(plain(&real)),
            None => Err(format!("The folder {caller_cwd} no longer exists.")),
        };
    };
    let Some(real) = real_folder(&Path::new(from_cwd).join(requested)) else {
        return Err(format!("{requested} is not an existing folder."));
    };
    let inside = std::iter::once(caller_cwd)
        .chain(project_folders.iter().map(String::as_str))
        .filter(|root| !root.is_empty())
        .filter_map(|root| real_folder(Path::new(root)))
        .any(|root| real.starts_with(root));
    if !inside {
        return Err(format!(
            "{requested} is outside your folder and every project folder in Dawsha."
        ));
    }
    Ok(plain(&real))
}
