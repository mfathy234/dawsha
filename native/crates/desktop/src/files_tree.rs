//! The Files explorer's tree rows: the project's folders and files in display order, folders first, with the
//! git-ignored files left out unless they are asked for. Pure, so the rows are tested without a window.

use std::collections::{BTreeMap, BTreeSet, HashSet};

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

#[derive(Debug, Clone)]
struct Node {
    path: String,
    name: String,
    folder: bool,
    ignored: bool,
}

/// The parent folder of a project-relative path, or "" for the top level.
fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn node(path: &str, folder: bool, ignored: bool) -> Node {
    Node {
        path: path.to_string(),
        name: name_of(path).to_string(),
        folder,
        ignored,
    }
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

/// Groups the nodes under their parent folder, folders first, then by name without case.
fn by_parent(nodes: Vec<Node>) -> BTreeMap<String, Vec<Node>> {
    let mut map: BTreeMap<String, Vec<Node>> = BTreeMap::new();
    for entry in nodes {
        map.entry(parent_of(&entry.path).to_string())
            .or_default()
            .push(entry);
    }
    for children in map.values_mut() {
        children.sort_by(|a, b| {
            b.folder
                .cmp(&a.folder)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.name.cmp(&b.name))
        });
    }
    map
}

fn push_children(
    map: &BTreeMap<String, Vec<Node>>,
    parent: &str,
    depth: usize,
    open: &HashSet<String>,
    rows: &mut Vec<TreeRow>,
) {
    let Some(children) = map.get(parent) else {
        return;
    };
    for child in children {
        let expanded = child.folder && open.contains(&child.path);
        rows.push(TreeRow {
            path: child.path.clone(),
            name: child.name.clone(),
            depth,
            folder: child.folder,
            ignored: child.ignored,
            open: expanded,
        });
        if expanded {
            push_children(map, &child.path, depth + 1, open, rows);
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
    let shown_ignored: &[String] = if show_ignored { ignored } else { &[] };
    let visible_folders = folders_of(files.iter());
    let ignored_folders = folders_of(shown_ignored.iter());
    let mut nodes: Vec<Node> = Vec::new();
    for folder in &visible_folders {
        nodes.push(node(folder, true, false));
    }
    for folder in ignored_folders.difference(&visible_folders) {
        nodes.push(node(folder, true, true));
    }
    nodes.extend(files.iter().map(|path| node(path, false, false)));
    nodes.extend(shown_ignored.iter().map(|path| node(path, false, true)));
    let map = by_parent(nodes);
    let mut rows = Vec::new();
    push_children(&map, "", 0, open, &mut rows);
    rows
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
