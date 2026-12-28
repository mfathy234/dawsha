//! What added projects left behind: linked worktrees, build folders and finished branches. Listing and measuring only
//! read. [`delete_leftover`] lists again and checks every lock before it removes one item; doubt means locked.

mod builds;
mod delete;
mod measure;
mod trees;

pub(crate) use builds::has_manifest;
pub use delete::delete_leftover;
pub use measure::{measure, Measured};

use crate::repo_lock::try_lock_repo;
use crate::worktree_git::{git, GIT_TIMEOUT};
use crate::worktree_inspect::refresh_remotes;
use crate::worktree_paths::{local_real, on_this_pc};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::Path;

/// Which section of the list an item belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeftKind {
    Worktree,
    Build,
    Branch,
}

/// Why an item that is not locked can go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// Merged, at this second since the Unix epoch.
    Merged(i64),
    Pushed,
    Gone,
    Rebuild,
    Reinstall,
    /// The main branch a finished branch is merged into.
    MergedInto(String),
}

/// One thing that was left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    pub id: String,
    pub kind: LeftKind,
    /// The added project it was found for.
    pub project: String,
    /// The main checkout, for worktrees and branches.
    pub repo: String,
    /// The folder to delete; empty for a branch.
    pub path: String,
    /// The folder's or the branch's name.
    pub name: String,
    pub branch: String,
    /// The head commit when listed, for worktrees and branches.
    pub sha: String,
    /// Why it cannot be deleted.
    pub lock: Option<String>,
    pub note: Note,
    /// Whether it starts ticked.
    pub safe: bool,
}

/// What is working right now, as the app knows it.
#[derive(Debug, Clone, Default)]
pub struct InUse {
    /// Folders of open sessions and unfinished runs.
    pub sessions: Vec<String>,
    /// Folders a command is running in.
    pub runs: Vec<String>,
    /// Branch to head commit of pull requests known to be merged.
    pub merged_heads: HashMap<String, String>,
}

/// One look at some projects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    pub items: Vec<Leftover>,
    /// Each project that is a repository, with its main checkout.
    pub repos: Vec<(String, String)>,
    pub problems: Vec<String>,
}

/// The same item keeps the same id while the app runs.
fn id_of(kind: LeftKind, repo: &str, path: &str, branch: &str) -> String {
    let mut hash = DefaultHasher::new();
    (kind, repo, path, branch).hash(&mut hash);
    format!("c{:012x}", hash.finish() & 0xffff_ffff_ffff)
}

/// A folder spelled for comparing: its real place, forward slashes, no case.
fn spelled(folder: &str) -> String {
    local_real(Path::new(folder))
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

/// Whether any of the folders is `root` or lies inside it.
fn any_inside(root: &str, folders: &[String]) -> bool {
    let root = spelled(root);
    folders
        .iter()
        .filter(|folder| !folder.is_empty())
        .any(|folder| {
            let folder = spelled(folder);
            folder == root || folder.starts_with(&format!("{root}/"))
        })
}

/// Whether `folder` is `root` or lies inside it. Nothing lies inside an empty root.
pub fn inside_folder(root: &str, folder: &str) -> bool {
    !root.is_empty() && any_inside(root, &[folder.to_string()])
}

fn main_checkout(project: &str) -> Option<String> {
    let listed = git(
        Path::new(project),
        &["worktree", "list", "--porcelain", "-z"],
        GIT_TIMEOUT,
    );
    let trees = crate::worktree_list::parse_worktree_list(&listed.stdout);
    listed
        .ok
        .then(|| trees.first().map(|tree| tree.path.clone()))?
}

/// Lists what the projects left behind, without sizes. `fetch` asks the remotes first, when the person asked to look
/// again. `only` leaves the other kinds out.
pub fn list_leftovers(
    projects: &[String],
    in_use: &InUse,
    fetch: bool,
    only: Option<LeftKind>,
) -> Listing {
    let wants = |kind| only.is_none_or(|only| only == kind);
    let mut listing = Listing::default();
    let mut repos = HashSet::new();
    let mut folders = HashSet::new();
    for project in projects {
        let folder = Path::new(project);
        if !on_this_pc(folder) || !folder.is_dir() {
            continue;
        }
        let Some(main) = main_checkout(project) else {
            continue;
        };
        if on_this_pc(Path::new(&main)) {
            listing.repos.push((project.clone(), main.clone()));
        }
        if wants(LeftKind::Build) {
            for item in builds::list(project, in_use) {
                if folders.insert(spelled(&item.path)) {
                    listing.items.push(item);
                }
            }
        }
        if !on_this_pc(Path::new(&main)) || !repos.insert(spelled(&main)) {
            continue;
        }
        if fetch {
            let _lock = try_lock_repo(&main);
            if let Some(problem) = refresh_remotes(Path::new(&main)) {
                listing
                    .problems
                    .push(format!("Could not fetch {project}: {problem}"));
            }
        }
        if wants(LeftKind::Worktree) {
            listing
                .items
                .extend(trees::worktrees(project, &main, projects, in_use));
        }
        if wants(LeftKind::Branch) {
            listing.items.extend(trees::branches(project, &main));
        }
    }
    listing
}
