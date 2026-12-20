//! Whether a file lies inside a project root, the check the Electron code runs before it touches a path.

use crate::paths::fold_case;
use dawsha_git::normalize_lexically;
use std::path::{Component, Path};

/// Whether `file` is the project root or lies inside it. Both are normalised and compared case-folded on Windows,
/// so a sibling such as `project2` never counts, and a path with a `..` part is refused.
pub fn contains_project_path(root: &Path, file: &Path) -> bool {
    if file
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return false;
    }
    let root = fold_case(&normalize_lexically(root));
    let file = fold_case(&normalize_lexically(file));
    file.starts_with(&root)
}
