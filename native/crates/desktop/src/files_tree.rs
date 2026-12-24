//! The Files explorer's tree rows: the project's folders and files in display order, folders first, with the
//! git-ignored files left out unless they are asked for. Pure, so the rows are tested without a window.

use std::collections::{BTreeSet, HashMap, HashSet};

/// One row of the explorer: a folder or file, how deep it sits, and whether git ignores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    /// The project-relative path with forward slashes.
    pub path: String,
    /// The last segment of the path, as the tree shows it.
    pub name: String,
    /// How many folders enclose the row.
    pub depth: usize,
    pub folder: bool,
    pub ignored: bool,
    /// Whether the folder is open (always false for a file).
    pub open: bool,
}

/// The parent folder of a project-relative path, or "" for the top level.
fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Every folder above the given paths, as a set.
fn folders_of<'a>(paths: impl Iterator<Item = &'a String>) -> BTreeSet<String> {
    let mut folders = BTreeSet::new();
    for path in paths {
        let mut parent = parent_of(path);
        while !parent.is_empty() {
            if !folders.insert(parent.to_string()) {
                break;
            }
            parent = parent_of(parent);
        }
    }
    folders
}

/// One child of a folder, pointing into the listing so the index keeps no second copy of the file paths.
#[derive(Debug, Clone, Copy)]
enum Child {
    Folder(u32),
    File(u32),
    Ignored(u32),
}

#[derive(Debug)]
struct Folder {
    path: String,
    ignored: bool,
    children: Vec<Child>,
}

/// One row of the open tree, small enough to keep for every row of a large project.
#[derive(Debug, Clone, Copy)]
pub struct Flat {
    child: Child,
    depth: u16,
    open: bool,
}

/// A listing grouped by folder and sorted, built once per listing. The first folder is the top level.
/// Every method takes the slices it was built from.
#[derive(Debug)]
pub struct TreeIndex {
    folders: Vec<Folder>,
}

impl TreeIndex {
    pub fn new(files: &[String], ignored: &[String], show_ignored: bool) -> Self {
        let shown_ignored: &[String] = if show_ignored { ignored } else { &[] };
        let visible_folders = folders_of(files.iter());
        let ignored_folders = folders_of(shown_ignored.iter());
        let mut folders = vec![Folder {
            path: String::new(),
            ignored: false,
            children: Vec::new(),
        }];
        let only_ignored = ignored_folders.difference(&visible_folders);
        let named = visible_folders.iter().map(|path| (path, false));
        folders.extend(named.chain(only_ignored.map(|path| (path, true))).map(
            |(path, ignored)| Folder {
                path: path.clone(),
                ignored,
                children: Vec::new(),
            },
        ));
        let ids: HashMap<&str, usize> = folders
            .iter()
            .enumerate()
            .map(|(id, folder)| (folder.path.as_str(), id))
            .collect();
        let mut children: Vec<Vec<Child>> = vec![Vec::new(); folders.len()];
        let mut put = |path: &str, child: Child| {
            if let Some(&parent) = ids.get(parent_of(path)) {
                children[parent].push(child);
            }
        };
        for (id, folder) in folders.iter().enumerate().skip(1) {
            put(&folder.path, Child::Folder(id as u32));
        }
        for (id, path) in files.iter().enumerate() {
            put(path, Child::File(id as u32));
        }
        for (id, path) in shown_ignored.iter().enumerate() {
            put(path, Child::Ignored(id as u32));
        }
        for list in &mut children {
            list.sort_by_cached_key(|child| {
                let (path, file) = match *child {
                    Child::Folder(id) => (&folders[id as usize].path, false),
                    Child::File(id) => (&files[id as usize], true),
                    Child::Ignored(id) => (&shown_ignored[id as usize], true),
                };
                let name = name_of(path);
                (file, name.to_lowercase(), name.to_string())
            });
        }
        for (folder, list) in folders.iter_mut().zip(children) {
            folder.children = list;
        }
        Self { folders }
    }

    fn path<'a>(&'a self, child: Child, files: &'a [String], ignored: &'a [String]) -> &'a str {
        match child {
            Child::Folder(id) => &self.folders[id as usize].path,
            Child::File(id) => &files[id as usize],
            Child::Ignored(id) => &ignored[id as usize],
        }
    }

    /// The path of a row.
    pub fn row_path<'a>(
        &'a self,
        flat: Flat,
        files: &'a [String],
        ignored: &'a [String],
    ) -> &'a str {
        self.path(flat.child, files, ignored)
    }

    /// The rows of the tree with the folders in `open` expanded, keeping those whose path holds `filter`
    /// (already trimmed and lowercased).
    pub fn flat(
        &self,
        files: &[String],
        ignored: &[String],
        open: &HashSet<String>,
        filter: &str,
    ) -> Vec<Flat> {
        let mut rows = Vec::new();
        self.push_children(0, 0, (files, ignored), open, filter, &mut rows);
        rows
    }

    fn push_children(
        &self,
        parent: usize,
        depth: u16,
        lists: (&[String], &[String]),
        open: &HashSet<String>,
        filter: &str,
        rows: &mut Vec<Flat>,
    ) {
        for &child in &self.folders[parent].children {
            let path = self.path(child, lists.0, lists.1);
            let expanded = matches!(child, Child::Folder(_)) && open.contains(path);
            if filter.is_empty() || path.to_lowercase().contains(filter) {
                rows.push(Flat {
                    child,
                    depth,
                    open: expanded,
                });
            }
            if let (true, Child::Folder(id)) = (expanded, child) {
                self.push_children(id as usize, depth + 1, lists, open, filter, rows);
            }
        }
    }

    /// The row as the tree draws it.
    pub fn row(&self, flat: Flat, files: &[String], ignored: &[String]) -> TreeRow {
        let path = self.path(flat.child, files, ignored);
        TreeRow {
            path: path.to_string(),
            name: name_of(path).to_string(),
            depth: usize::from(flat.depth),
            folder: matches!(flat.child, Child::Folder(_)),
            ignored: match flat.child {
                Child::Folder(id) => self.folders[id as usize].ignored,
                Child::File(_) => false,
                Child::Ignored(_) => true,
            },
            open: flat.open,
        }
    }
}

/// The explorer rows for a listing. `open` holds the folders the user expanded; a folder that only holds
/// ignored files is itself marked ignored, and the ignored files appear only when `show_ignored` is set.
pub fn tree_rows(
    files: &[String],
    ignored: &[String],
    show_ignored: bool,
    open: &HashSet<String>,
) -> Vec<TreeRow> {
    let index = TreeIndex::new(files, ignored, show_ignored);
    index
        .flat(files, ignored, open, "")
        .into_iter()
        .map(|flat| index.row(flat, files, ignored))
        .collect()
}

/// The names of the files and folders directly inside `parent` (project-relative, "" for the top level),
/// ignored ones included, sorted. The new-name check reads them so a name cannot clash with a sibling.
pub fn child_names(files: &[String], ignored: &[String], parent: &str) -> Vec<String> {
    let mut names = BTreeSet::new();
    for path in files.iter().chain(ignored.iter()) {
        if parent_of(path) == parent {
            names.insert(name_of(path).to_string());
        }
        let mut ancestor = parent_of(path);
        while !ancestor.is_empty() {
            if parent_of(ancestor) == parent {
                names.insert(name_of(ancestor).to_string());
            }
            ancestor = parent_of(ancestor);
        }
    }
    names.into_iter().collect()
}

/// The project-relative path of `name` inside `parent` ("" for the top level).
pub fn child_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

/// Whether `path` is a folder of the listing: some file or ignored file sits inside it.
pub fn is_folder(files: &[String], ignored: &[String], path: &str) -> bool {
    files.iter().chain(ignored.iter()).any(|entry| {
        entry
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'))
    })
}
