//! What the explorer works out once and reuses between redraws: the tree's index, the rows that show and the Git
//! letters and counts.

use super::FilesState;
use crate::files_tree::{Flat, TreeIndex, TreeRow};
use std::cell::{Ref, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Where the explorer's lists are scrolled to, in pixels.
#[derive(Debug, Clone, Copy, Default)]
pub struct ListsAt {
    pub tree: f32,
    pub changes: f32,
    pub sessions: f32,
}

/// One of the explorer's scrolling lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerList {
    Tree,
    Changes,
    Sessions,
}

#[derive(Default)]
pub struct Indexes {
    tree: RefCell<Tree>,
    git: RefCell<GitMarks>,
}

#[derive(Default)]
struct Tree {
    /// The listing's two slices and the ignored switch the index was built from.
    built_from: (usize, usize, usize, usize, bool),
    index: Option<Arc<TreeIndex>>,
    open: HashSet<String>,
    filter: String,
    rows: Option<Arc<Vec<Flat>>>,
}

/// The letter of each changed file and how many changed files each folder holds.
#[derive(Default)]
pub struct GitMarks {
    built_from: Option<(usize, usize)>,
    letters: HashMap<String, Option<&'static str>>,
    counts: HashMap<String, usize>,
}

impl GitMarks {
    pub fn letter(&self, path: &str) -> Option<&'static str> {
        self.letters.get(path).copied().flatten()
    }

    pub fn changed_in(&self, folder: &str) -> Option<usize> {
        self.counts.get(folder).copied()
    }
}

impl FilesState {
    /// The listing changed: the tree is indexed again at its next use.
    pub fn forget_tree(&self) {
        *self.indexes.tree.borrow_mut() = Tree::default();
    }

    /// The Git status changed.
    pub fn forget_marks(&self) {
        *self.indexes.git.borrow_mut() = GitMarks::default();
    }

    /// The index and the rows of the open tree whose path holds `filter` (trimmed and lowercased).
    pub fn shown_rows(&self, filter: &str) -> Option<(Arc<TreeIndex>, Arc<Vec<Flat>>)> {
        let listing = self.listing.as_ref()?;
        let (files, ignored) = (&listing.files, &listing.ignored);
        let from = (
            files.as_ptr() as usize,
            files.len(),
            ignored.as_ptr() as usize,
            ignored.len(),
            self.show_ignored,
        );
        let mut tree = self.indexes.tree.borrow_mut();
        if tree.built_from != from {
            *tree = Tree {
                built_from: from,
                ..Tree::default()
            };
        }
        let index = tree
            .index
            .get_or_insert_with(|| Arc::new(TreeIndex::new(files, ignored, self.show_ignored)))
            .clone();
        if tree.open != self.open_folders || tree.filter != filter {
            tree.open.clone_from(&self.open_folders);
            tree.filter = filter.to_string();
            tree.rows = None;
        }
        let rows = tree
            .rows
            .get_or_insert_with(|| Arc::new(index.flat(files, ignored, &self.open_folders, filter)))
            .clone();
        Some((index, rows))
    }

    /// The explorer's rows for the listing as it is now.
    pub fn tree_rows(&self) -> Vec<TreeRow> {
        let (Some(listing), Some((index, rows))) = (&self.listing, self.shown_rows("")) else {
            return Vec::new();
        };
        rows.iter()
            .map(|flat| index.row(*flat, &listing.files, &listing.ignored))
            .collect()
    }

    pub fn git_marks(&self) -> Ref<'_, GitMarks> {
        let files = self.scm.status.as_ref().map(|status| &status.info.files);
        let from = files.map(|files| (files.as_ptr() as usize, files.len()));
        if self.indexes.git.borrow().built_from != from {
            let mut marks = GitMarks {
                built_from: from,
                ..GitMarks::default()
            };
            for file in files.into_iter().flatten() {
                let either = |code| file.index == code || file.worktree == code;
                let letter = if file.conflicted {
                    Some("!")
                } else if file.untracked || either('A') {
                    Some("A")
                } else if either('D') {
                    Some("D")
                } else if either('R') {
                    Some("R")
                } else if either('M') {
                    Some("M")
                } else {
                    None
                };
                marks.letters.entry(file.path.clone()).or_insert(letter);
                for (at, _) in file.path.match_indices('/') {
                    *marks.counts.entry(file.path[..at].to_string()).or_default() += 1;
                }
            }
            *self.indexes.git.borrow_mut() = marks;
        }
        self.indexes.git.borrow()
    }
}
