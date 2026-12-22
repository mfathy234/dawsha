//! Bounded Git dirty reports, untracked folders, and safe root .gitignore updates.

use dawsha_git::{repo_root, run_git, QUICK_TIMEOUT};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

const MAX_NEW_FILES: usize = 5_000;
const MAX_FOLDERS: usize = 40;
const MAX_IGNORE_BYTES: u64 = 1024 * 1024;
const BUDGET: Duration = Duration::from_secs(6);

/// Summary of tracked and untracked changes with the Electron scan limits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirtyReport {
    /// Changed tracked files, including staged changes.
    pub modified: usize,
    /// New files.
    pub untracked: usize,
    /// Sum of new regular file sizes.
    pub bytes: u64,
    /// Whether time or file count capped the result.
    pub capped: bool,
}

/// An untracked directory that Git would otherwise collapse into one tree row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UntrackedFolder {
    /// Repository relative path with `/` separators and a trailing slash.
    pub path: String,
    /// New files within the folder.
    pub files: usize,
    /// Sum of regular file sizes.
    pub bytes: u64,
    /// Whether the scan reached a limit.
    pub capped: bool,
}

/// Counts tracked changes and bounded new-file sizes.
pub fn dirty_report(folder: &str) -> Result<DirtyReport, String> {
    let root = root(folder)?;
    let status = run_git(
        Path::new(&root),
        &["status", "--porcelain=v2", "-z", "--untracked-files=no"],
        QUICK_TIMEOUT,
    )?;
    let modified = String::from_utf8_lossy(&status.stdout)
        .split('\0')
        .filter(|row| row.starts_with('1') || row.starts_with('2') || row.starts_with('u'))
        .count();
    let (paths, capped) = new_paths(Path::new(&root), None)?;
    let (bytes, size_capped) = sizes(Path::new(&root), &paths);
    Ok(DirtyReport {
        modified,
        untracked: paths.len(),
        bytes,
        capped: capped || size_capped,
    })
}

/// Finds untracked folders and reports their file counts and sizes.
pub fn untracked_folders(folder: &str) -> Result<Vec<UntrackedFolder>, String> {
    let root = root(folder)?;
    let output = run_git(
        Path::new(&root),
        &["status", "--porcelain=v1", "-z", "--untracked-files=normal"],
        QUICK_TIMEOUT,
    )?;
    let dirs: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter_map(|row| row.strip_prefix("?? ").filter(|path| path.ends_with('/')))
        .take(MAX_FOLDERS)
        .map(str::to_string)
        .collect();
    let mut result = Vec::new();
    for path in dirs {
        let (files, capped) = new_paths(Path::new(&root), Some(&path))?;
        if files.is_empty() {
            continue;
        }
        let (bytes, size_capped) = sizes(Path::new(&root), &files);
        result.push(UntrackedFolder {
            path,
            files: files.len(),
            bytes,
            capped: capped || size_capped,
        });
    }
    Ok(result)
}

/// Adds one root-anchored ignore entry for a real, wholly untracked folder.
pub fn add_git_ignore(folder: &str, relative: &str) -> Result<(String, bool), String> {
    let path = checked_ignore_path(relative)?;
    let root = root(folder)?;
    let root_path = Path::new(&root)
        .canonicalize()
        .map_err(|_| "Could not resolve the repository folder.".to_string())?;
    let target = root_path.join(Path::new(&path));
    let metadata = fs::symlink_metadata(&target)
        .map_err(|_| format!("{path}/ is not a folder in this repository."))?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(format!("{path}/ is not a folder in this repository."));
    }
    let actual = target
        .canonicalize()
        .map_err(|_| "Could not resolve the folder to ignore.".to_string())?;
    if !actual.starts_with(&root_path) {
        return Err("The folder to ignore is outside this repository.".to_string());
    }
    let tracked = run_git(
        &root_path,
        &["ls-files", "-z", "--", &format!("{path}/")],
        QUICK_TIMEOUT,
    )?;
    if !tracked.stdout.is_empty() {
        return Err(format!(
            "{path}/ has files git already tracks, so ignoring it would not stop them showing up."
        ));
    }
    let entry = ignore_entry(&path);
    let ignore = root_path.join(".gitignore");
    let existing = match fs::symlink_metadata(&ignore) {
        Ok(info)
            if info.is_file()
                && !info.file_type().is_symlink()
                && info.len() <= MAX_IGNORE_BYTES =>
        {
            fs::read_to_string(&ignore)
                .map_err(|_| "Could not read the .gitignore in this repository.".to_string())?
        }
        Ok(_) => return Err("Could not read the .gitignore in this repository.".to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return Err("Could not read the .gitignore in this repository.".to_string()),
    };
    let wanted = entry.trim_start_matches('/').trim_end_matches('/');
    if existing.lines().any(|line| {
        line.trim_end_matches('\r')
            .trim_start_matches('/')
            .trim_end_matches('/')
            == wanted
    }) {
        return Ok((entry, false));
    }
    let eol = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let lead = if existing.is_empty() || existing.ends_with('\n') {
        ""
    } else {
        eol
    };
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(ignore)
        .map_err(|_| "Could not write the .gitignore file.".to_string())?;
    file.write_all(format!("{lead}{entry}{eol}").as_bytes())
        .map_err(|_| "Could not write the .gitignore file.".to_string())?;
    Ok((entry, true))
}

fn root(folder: &str) -> Result<String, String> {
    repo_root(folder).ok_or_else(|| "This folder is not a git repository.".to_string())
}

fn checked_ignore_path(value: &str) -> Result<String, String> {
    if value.is_empty() {
        return Err("Choose a folder to ignore.".to_string());
    }
    if value.chars().count() > 1024 {
        return Err("That path is too long.".to_string());
    }
    if value.chars().any(|ch| ch.is_control()) {
        return Err("That path has characters a .gitignore line cannot hold.".to_string());
    }
    if value.starts_with('/') || value.contains('\\') || Path::new(value).is_absolute() {
        return Err("Use a path inside the repository, like downloads/.".to_string());
    }
    let clean = value.trim_end_matches('/');
    if clean == ".git"
        || clean
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err("The path must stay inside the repository.".to_string());
    }
    if Path::new(clean)
        .components()
        .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("The path must stay inside the repository.".to_string());
    }
    Ok(clean.to_string())
}

fn ignore_entry(path: &str) -> String {
    let escaped = path
        .split('/')
        .map(|part| {
            let mut result = String::new();
            for (index, ch) in part.chars().enumerate() {
                if matches!(ch, '\\' | '*' | '?' | '[' | ']')
                    || (index == 0 && matches!(ch, '#' | '!'))
                    || (ch == ' ' && index + 1 == part.chars().count())
                {
                    result.push('\\');
                }
                result.push(ch);
            }
            result
        })
        .collect::<Vec<_>>()
        .join("/");
    format!("/{escaped}/")
}

fn new_paths(root: &Path, scope: Option<&str>) -> Result<(Vec<String>, bool), String> {
    let mut args = vec!["ls-files", "--others", "--exclude-standard", "-z"];
    if scope.is_some() {
        args.push("--");
    }
    let output = if let Some(path) = scope {
        run_git(
            root,
            &[
                "ls-files",
                "--others",
                "--exclude-standard",
                "-z",
                "--",
                path,
            ],
            BUDGET,
        )?
    } else {
        run_git(root, &args, BUDGET)?
    };
    let mut paths: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .take(MAX_NEW_FILES + 1)
        .map(str::to_string)
        .collect();
    let capped = paths.len() > MAX_NEW_FILES;
    paths.truncate(MAX_NEW_FILES);
    Ok((paths, capped))
}

fn sizes(root: &Path, paths: &[String]) -> (u64, bool) {
    let started = Instant::now();
    let mut bytes = 0u64;
    for path in paths {
        if started.elapsed() > BUDGET {
            return (bytes, true);
        }
        let full: PathBuf = root.join(path);
        if let Ok(info) = fs::symlink_metadata(full) {
            if info.is_file() && !info.file_type().is_symlink() {
                bytes = bytes.saturating_add(info.len());
            }
        }
    }
    (bytes, false)
}
