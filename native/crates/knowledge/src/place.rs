//! Which project a folder belongs to, and keeping a fact's files inside it. Network and device paths are refused from
//! their text, before any file call. No program is run.

use crate::PATH_MAX;
use dawsha_core::local_path::{is_local, stays_local};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Folders looked through above a folder for its repository.
const ABOVE_MAX: usize = 40;
/// The most bytes of a `.git` pointer file read.
const POINTER_MAX: u64 = 4 * 1024;
/// A file larger than this is compared by its size alone.
const HASHED_MAX: u64 = 4 * 1024 * 1024;

/// One project: the main checkout of a repository, or a plain folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The main checkout, however it was written; every worktree of it gives the same key.
    pub key: String,
    /// The main checkout.
    pub root: PathBuf,
    /// The checkout the folder is in, which may be a worktree.
    pub checkout: PathBuf,
}

/// One project folder, however it was written.
pub fn key(folder: &str) -> String {
    folder
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

fn usable(path: &Path) -> bool {
    is_local(path) && stays_local(path)
}

fn pointer(file: &Path) -> Option<String> {
    if !usable(file) {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(file)
        .ok()?
        .take(POINTER_MAX)
        .read_to_string(&mut text)
        .ok()?;
    Some(text.trim().to_string())
}

fn tidy(path: &Path) -> String {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    key(&out.to_string_lossy())
}

/// The main checkout a worktree's `.git` file points at. The repository must point back at this worktree, so a folder
/// cannot claim to be another project by writing the file itself.
fn main_of(worktree: &Path) -> Option<PathBuf> {
    let dot = worktree.join(".git");
    let text = pointer(&dot)?;
    let target = worktree.join(text.strip_prefix("gitdir:")?.trim());
    if !usable(&target) {
        return None;
    }
    let trees = target.parent()?;
    let git = trees.parent()?;
    if trees.file_name()? != "worktrees" || git.file_name()? != ".git" {
        return None;
    }
    let back = target.join(pointer(&target.join("gitdir"))?);
    if tidy(&back) != tidy(&dot) {
        return None;
    }
    git.parent().map(Path::to_path_buf)
}

/// The project `folder` belongs to. A folder that is not local, or in no repository, is its own project.
pub fn place(folder: &str) -> Place {
    let start = PathBuf::from(folder);
    let found = usable(&start)
        .then(|| {
            start
                .ancestors()
                .take(ABOVE_MAX)
                // A `.git` that is there at all ends the walk, so a link is judged before it is followed.
                .find(|above| above.join(".git").symlink_metadata().is_ok())
                .map(Path::to_path_buf)
        })
        .flatten()
        .filter(|above| usable(&above.join(".git")) && above.join(".git").exists());
    let checkout = found.unwrap_or(start);
    let dot = checkout.join(".git");
    let linked = usable(&dot) && dot.is_file();
    let root = linked
        .then(|| main_of(&checkout))
        .flatten()
        .unwrap_or_else(|| checkout.clone());
    Place {
        key: key(&root.to_string_lossy()),
        root,
        checkout,
    }
}

/// What a person is told where no project can be.
pub const NOT_A_PROJECT: &str =
    "This is your home folder or a whole drive, not a project, so Knowledge is off here.";

/// Whether the folder under `key` is too wide to be a project: a drive root, the home folder or a folder above it.
pub fn too_wide(key_of_folder: &str, home: Option<&Path>) -> bool {
    let drive = key_of_folder.len() <= 2;
    let holds_home = home.is_some_and(|home| {
        let home = key(&home.to_string_lossy());
        home == key_of_folder || home.starts_with(&format!("{key_of_folder}/"))
    });
    drive || holds_home
}

/// A part of a path that Windows would take for a device or a second stream of a file.
fn odd_part(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim();
    let stem = stem.to_ascii_uppercase();
    let port = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|rest| rest.len() == 1 && rest.chars().all(|c| c.is_ascii_digit()))
    };
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    );
    part.contains(':') || part.ends_with(['.', ' ']) || device || port("COM") || port("LPT")
}

fn plain(path: &Path) -> bool {
    path.components().all(|part| match part {
        Component::Normal(name) => !odd_part(&name.to_string_lossy()),
        Component::Prefix(_) | Component::RootDir | Component::CurDir => true,
        Component::ParentDir => false,
    })
}

/// The file `given` names inside `root`, as its path from the root with forward slashes, and its full path. None for
/// anything outside the root, a folder, or a file that is not there.
pub fn file_in(root: &Path, given: &str) -> Option<(String, PathBuf)> {
    let given = Path::new(given);
    let fits = given.as_os_str().len() <= 4 * PATH_MAX && is_local(given) && plain(given);
    if !fits || !usable(root) {
        return None;
    }
    let joined = root.join(given);
    if !usable(&joined) {
        return None;
    }
    let real_root = std::fs::canonicalize(root).ok()?;
    let real = std::fs::canonicalize(&joined).ok()?;
    let inside = real.strip_prefix(&real_root).ok()?;
    let relative = inside.to_string_lossy().replace('\\', "/");
    real.is_file().then_some((relative, real))
}

/// The content hash of a file, or its size when it is too large to read each time.
pub fn hash(file: &Path) -> Option<String> {
    let size = std::fs::metadata(file).ok()?.len();
    if size > HASHED_MAX {
        return Some(format!("size:{size}"));
    }
    let bytes = std::fs::read(file).ok()?;
    Some(
        Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    )
}
