//! The folder a started agent works in. It must exist and sit inside the caller's own folder or a known project, with links
//! resolved, so an agent cannot point a new agent at the rest of the disk. Reads the disk: call it off the window's thread.

use std::path::{Path, PathBuf};

/// Whether `path` names a network share or a device that no trusted folder holds, judged from the text alone.
pub fn is_foreign_path(path: &str, trusted: &[&str]) -> bool {
    let path = path.replace('/', "\\");
    let remote = path.starts_with(r"\\") || path.starts_with(r"\??\");
    remote && !trusted.iter().any(|folder| holds(folder, &path))
}

/// Whether `path` is `folder` or lies under it by its words; a `..` step never counts.
fn holds(folder: &str, path: &str) -> bool {
    let folder = folder.replace('/', "\\");
    let folder = folder.trim_end_matches('\\');
    let mut parts = path.split('\\');
    !folder.is_empty()
        && !path.split('\\').any(|part| part == "..")
        && folder.split('\\').all(|word| {
            parts
                .next()
                .is_some_and(|part| part.eq_ignore_ascii_case(word))
        })
}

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
    let trusted: Vec<&str> = std::iter::once(caller_cwd)
        .chain(project_folders.iter().map(String::as_str))
        .collect();
    let joined = Path::new(from_cwd).join(requested);
    if [requested, &joined.to_string_lossy()]
        .iter()
        .any(|path| is_foreign_path(path, &trusted))
    {
        return Err(format!(
            "{requested} is a network or device path outside your folder and every project folder in Dawsha."
        ));
    }
    let Some(real) = real_folder(&joined) else {
        return Err(format!("{requested} is not an existing folder."));
    };
    let inside = trusted
        .into_iter()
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
