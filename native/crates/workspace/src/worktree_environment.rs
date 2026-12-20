//! Local files a new worktree may copy from the main checkout: reading and saving `.worktreeinclude`, and copying only the
//! ignored files it selects, with every link and destination checked first.

use crate::worktree_ignored::ignored_files;
use crate::worktree_include::{
    matches_worktree_include, parse_worktree_include, suggest_local_files,
};
use crate::worktree_roots::MainCheckouts;
use crate::worktree_setup_detect::{detect_setup_commands, DetectedCommand};
use crate::worktree_setup_scan::setup_files;
use dawsha_git::{fold_case, inside_root, real_path};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The most bytes of local files one worktree may copy.
pub const MAX_COPY_BYTES: u64 = 50 * 1024 * 1024;
const MAX_INCLUDE_BYTES: u64 = 64 * 1024;
const INCLUDE_NAME: &str = ".worktreeinclude";
const MAX_PATTERNS: usize = 1_000;
const COPY_PREFIX: &str = "Worktree local files: ";

/// Whether `path` lies strictly inside `root`, comparing case-insensitively on Windows.
pub fn is_path_inside(root: &Path, path: &Path) -> bool {
    inside_root(&fold_case(root), &fold_case(path))
}

/// The suggestions and commands a project offers when a worktree is created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupInspection {
    pub exists: bool,
    pub patterns: String,
    pub suggestions: Vec<String>,
    pub commands: Vec<DetectedCommand>,
}

/// What a local-file copy brought over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopyOutcome {
    pub files: usize,
    pub bytes: u64,
}

struct IncludeFile {
    exists: bool,
    patterns: String,
}

fn main_root(checkouts: &mut MainCheckouts, folder: &str, now: Instant) -> Result<PathBuf, String> {
    let root = checkouts
        .main_checkout_of(folder, now)
        .ok_or_else(|| "This project is not a git repository.".to_string())?;
    real_path(Path::new(&root)).ok_or_else(|| format!("{root} cannot be read."))
}

fn read_include(root: &Path) -> Result<IncludeFile, String> {
    let path = root.join(INCLUDE_NAME);
    let info = match fs::symlink_metadata(&path) {
        Ok(info) => info,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(IncludeFile {
                exists: false,
                patterns: String::new(),
            })
        }
        Err(error) => return Err(error.to_string()),
    };
    let inside = real_path(&path).is_some_and(|real| is_path_inside(root, &real));
    if info.file_type().is_symlink() || !info.is_file() || !inside {
        return Err(
            ".worktreeinclude must be a regular file inside the main checkout.".to_string(),
        );
    }
    if info.len() > MAX_INCLUDE_BYTES {
        return Err(".worktreeinclude is too large. Keep it below 64 KB.".to_string());
    }
    let patterns = fs::read_to_string(&path).map_err(|error| error.to_string())?;
    Ok(IncludeFile {
        exists: true,
        patterns,
    })
}

/// The setup a project offers for new worktrees: its include rules, the local files to suggest and the commands to run.
pub fn inspect_worktree_setup(
    checkouts: &mut MainCheckouts,
    folder: &str,
    now: Instant,
) -> Result<SetupInspection, String> {
    let root = main_root(checkouts, folder, now)?;
    let include = read_include(&root)?;
    let ignored = ignored_files(&root, None)?;
    let safe: Vec<String> = ignored
        .into_iter()
        .filter(|path| {
            let full = root.join(path);
            real_path(&full).is_some_and(|real| is_path_inside(&root, &real))
                && fs::symlink_metadata(&full).is_ok_and(|info| info.is_file())
        })
        .collect();
    Ok(SetupInspection {
        exists: include.exists,
        patterns: include.patterns,
        suggestions: suggest_local_files(&safe),
        commands: detect_setup_commands(&setup_files(&root)?),
    })
}

/// Saves the include rules in the main checkout. Refuses text over 64 KB or more than 1,000 rules.
pub fn save_worktree_setup(
    checkouts: &mut MainCheckouts,
    folder: &str,
    patterns: &str,
    now: Instant,
) -> Result<(), String> {
    if patterns.contains('\0')
        || u64::try_from(patterns.len()).unwrap_or(u64::MAX) > MAX_INCLUDE_BYTES
        || parse_worktree_include(patterns).len() > MAX_PATTERNS
    {
        return Err("Keep .worktreeinclude below 64 KB and 1,000 patterns.".to_string());
    }
    let root = main_root(checkouts, folder, now)?;
    let current = read_include(&root)?;
    let mut options = OpenOptions::new();
    options.write(true);
    if current.exists {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    let mut file = options
        .open(root.join(INCLUDE_NAME))
        .map_err(|error| error.to_string())?;
    file.write_all(patterns.as_bytes())
        .map_err(|error| error.to_string())
}

fn segment_path(root: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

/// The nearest folder that exists above `path`, must be inside `target`, and must resolve inside it too.
fn check_destination(target: &Path, path: &Path) -> Result<(), String> {
    let mut parent = path.to_path_buf();
    while !parent.exists() {
        if !is_path_inside(target, &parent) {
            return Err("A local file destination leaves the new worktree.".to_string());
        }
        parent = match parent.parent() {
            Some(up) => up.to_path_buf(),
            None => return Err("A local file destination leaves the new worktree.".to_string()),
        };
    }
    let resolved = real_path(&parent)
        .ok_or_else(|| "A local file destination cannot be checked.".to_string())?;
    if resolved != target && !is_path_inside(target, &resolved) {
        return Err("A local file destination points outside the new worktree.".to_string());
    }
    Ok(())
}

struct Planned {
    source: PathBuf,
    destination: PathBuf,
    size: u64,
}

fn plan_copy(root: &Path, target: &Path, max_bytes: u64) -> Result<Vec<Planned>, String> {
    let include = read_include(root)?;
    let rules = parse_worktree_include(&include.patterns);
    let mut plan = Vec::new();
    let mut bytes: u64 = 0;
    for path in ignored_files(root, Some(&rules))? {
        if !matches_worktree_include(&path, &rules) {
            continue;
        }
        let source = segment_path(root, &path);
        let real =
            real_path(&source).ok_or_else(|| format!("Cannot copy {path}: it cannot be read."))?;
        if !is_path_inside(root, &real) {
            return Err(format!(
                "Cannot copy {path}: it points outside the main checkout."
            ));
        }
        let info = fs::symlink_metadata(&source).map_err(|error| error.to_string())?;
        if info.file_type().is_symlink() || !info.is_file() {
            continue;
        }
        bytes = bytes.saturating_add(info.len());
        if bytes > max_bytes {
            return Err(format!(
                "Local files exceed the {} MB copy limit. Narrow .worktreeinclude and try again.",
                max_bytes / (1024 * 1024)
            ));
        }
        plan.push(Planned {
            source,
            destination: segment_path(target, &path),
            size: info.len(),
        });
    }
    Ok(plan)
}

fn copy_one(file: &Planned) -> Result<(), String> {
    let info = fs::symlink_metadata(&file.source).map_err(|error| error.to_string())?;
    if !info.is_file() || info.len() != file.size {
        return Err("A local file changed while it was being copied. Try again.".to_string());
    }
    let mut source = File::open(&file.source).map_err(|error| error.to_string())?;
    let mut destination = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file.destination)
        .map_err(|error| error.to_string())?;
    io::copy(&mut source, &mut destination)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Copies only ignored, explicitly selected regular files into a new worktree. Never links or overwrites a file there.
pub fn copy_worktree_environment(
    checkouts: &mut MainCheckouts,
    folder: &str,
    destination: &str,
    max_bytes: u64,
    now: Instant,
) -> Result<CopyOutcome, String> {
    copy_inner(checkouts, folder, destination, max_bytes, now)
        .map_err(|error| format!("{COPY_PREFIX}{error}"))
}

fn copy_inner(
    checkouts: &mut MainCheckouts,
    folder: &str,
    destination: &str,
    max_bytes: u64,
    now: Instant,
) -> Result<CopyOutcome, String> {
    let root = main_root(checkouts, folder, now)?;
    let target = real_path(Path::new(destination))
        .ok_or_else(|| "The new worktree cannot be read.".to_string())?;
    if target == root {
        return Err("Local files must be copied to a separate worktree.".to_string());
    }
    if !read_include(&root)?.exists {
        return Ok(CopyOutcome { files: 0, bytes: 0 });
    }
    let plan = plan_copy(&root, &target, max_bytes)?;
    for file in &plan {
        check_destination(&target, &file.destination)?;
        if file.destination.exists() {
            let relative = file
                .destination
                .strip_prefix(&target)
                .unwrap_or(&file.destination);
            return Err(format!(
                "Cannot copy {}: it already exists in the new worktree.",
                relative.display()
            ));
        }
    }
    let mut bytes = 0u64;
    for file in &plan {
        if let Some(parent) = file.destination.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        check_destination(&target, &file.destination)?;
        copy_one(file)?;
        bytes = bytes.saturating_add(file.size);
    }
    Ok(CopyOutcome {
        files: plan.len(),
        bytes,
    })
}
