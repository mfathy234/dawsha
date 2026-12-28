//! Build folders: `target`, `node_modules`, `bin` and `obj` beside their manifest, ignored by git, with nothing tracked.

use super::{any_inside, id_of, InUse, LeftKind, Leftover, Note};
use crate::worktree_git::{git, GIT_TIMEOUT};
use dawsha_core::local_path::is_local;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 6;
const MAX_FOLDERS: usize = 20_000;
const MAX_FOUND: usize = 200;

/// Whether the manifest that makes `name` a build folder lies beside it.
pub(crate) fn has_manifest(parent: &Path, name: &str) -> bool {
    match name {
        "target" => parent.join("Cargo.toml").is_file(),
        "node_modules" => parent.join("package.json").is_file(),
        "bin" | "obj" => fs::read_dir(parent).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|end| end.eq_ignore_ascii_case("csproj"))
            })
        }),
        _ => false,
    }
}

/// Whether git ignores everything in the folder and tracks nothing there.
fn only_ignored(folder: &Path) -> bool {
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
        return false;
    };
    let name = name.to_string_lossy().into_owned();
    let tracked = git(parent, &["ls-files", "-z", "--", &name], GIT_TIMEOUT);
    if !tracked.ok || !tracked.stdout.is_empty() {
        return false;
    }
    let status = git(
        parent,
        &[
            "status",
            "--porcelain",
            "-z",
            "--ignored",
            "--untracked-files=normal",
            "--",
            &name,
        ],
        GIT_TIMEOUT,
    );
    let mut entries = status
        .stdout
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .peekable();
    status.ok && entries.peek().is_some() && entries.all(|entry| entry.starts_with("!! "))
}

/// The folder's real place, when it is a plain folder reached from `project` without any link.
pub(super) fn inside_project(project: &Path, folder: &Path) -> Option<PathBuf> {
    if !is_local(folder) {
        return None;
    }
    let info = fs::symlink_metadata(folder).ok()?;
    if info.file_type().is_symlink() || !info.is_dir() {
        return None;
    }
    let relative = folder.strip_prefix(project).ok()?;
    let root = fs::canonicalize(project).ok()?;
    let real = fs::canonicalize(folder).ok()?;
    let same = real
        .to_string_lossy()
        .eq_ignore_ascii_case(&root.join(relative).to_string_lossy());
    (same && real.starts_with(&root) && real != root).then_some(real)
}

/// Folders that look like build output, without entering links, other checkouts or what was found.
fn candidates(project: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![(project.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((folder, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            seen += 1;
            if seen > MAX_FOLDERS || found.len() >= MAX_FOUND {
                return found;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name == ".git" || path.join(".git").exists() {
                continue;
            }
            if has_manifest(&folder, &name) {
                found.push(path);
            } else if name != "node_modules" && depth < MAX_DEPTH {
                pending.push((path, depth + 1));
            }
        }
    }
    found.sort();
    found
}

/// The build folders of one project.
pub(super) fn list(project: &str, in_use: &InUse) -> Vec<Leftover> {
    let root = Path::new(project);
    let lock = if any_inside(project, &in_use.sessions) {
        Some("A session is open in this project".to_string())
    } else if any_inside(project, &in_use.runs) {
        Some("Something is running in this project".to_string())
    } else {
        None
    };
    candidates(root)
        .into_iter()
        .filter(|folder| inside_project(root, folder).is_some() && only_ignored(folder))
        .map(|folder| {
            let path = folder.to_string_lossy().into_owned();
            let name = folder
                .file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let note = if name == "node_modules" {
                Note::Reinstall
            } else {
                Note::Rebuild
            };
            Leftover {
                id: id_of(LeftKind::Build, project, &path, ""),
                kind: LeftKind::Build,
                project: project.to_string(),
                repo: String::new(),
                path,
                name,
                branch: String::new(),
                sha: String::new(),
                safe: lock.is_none(),
                lock: lock.clone(),
                note,
            }
        })
        .collect()
}
