//! The Files card of In this chat, prepared away from the window: the tree of the files a session
//! touched, and which of its rows are drawn. A long session lists thousands of files, so the tree
//! is built once per read and only a page of rows is drawn at a time.

use crate::panel::FileFilter;
use dawsha_agents::inventory::{ChatInventory, FileTouch};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Rows drawn before "Show more", and how many each press adds.
pub const PAGE: usize = 200;

const SCRATCH: &str = "Session scratchpad";
const OUTSIDE: &str = "Outside this project";

/// One folder of the tree. A file is its place in the inventory's list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folder {
    folders: BTreeMap<String, Folder>,
    files: BTreeMap<String, usize>,
    /// Files here and below.
    all: usize,
    /// The edited or created ones among them.
    changed: usize,
    /// The edited or created files directly here.
    changed_here: usize,
}

impl Folder {
    fn add(&mut self, parts: &[&str], index: usize) {
        match parts {
            [] => {}
            [name] => {
                self.files.insert((*name).to_string(), index);
            }
            [folder, rest @ ..] => {
                self.folders
                    .entry((*folder).to_string())
                    .or_default()
                    .add(rest, index);
            }
        }
    }

    fn count_up(&mut self, files: &[FileTouch]) {
        let edited = |index: &usize| files.get(*index).is_some_and(|file| file.edits > 0);
        self.changed_here = self.files.values().filter(|index| edited(index)).count();
        self.all = self.files.len();
        self.changed = self.changed_here;
        for inside in self.folders.values_mut() {
            inside.count_up(files);
            self.all += inside.all;
            self.changed += inside.changed;
        }
    }

    /// The listed files here and below.
    fn count(&self, filter: FileFilter) -> usize {
        match filter {
            FileFilter::All => self.all,
            FileFilter::Changed => self.changed,
            FileFilter::Read => self.all - self.changed,
        }
    }

    /// The listed files directly here.
    fn here(&self, filter: FileFilter) -> usize {
        match filter {
            FileFilter::All => self.files.len(),
            FileFilter::Changed => self.changed_here,
            FileFilter::Read => self.files.len() - self.changed_here,
        }
    }

    /// The only listed folder inside, when no file is listed beside it.
    fn only_folder(&self, filter: FileFilter) -> Option<(&String, &Folder)> {
        if self.here(filter) > 0 {
            return None;
        }
        let mut listed = self
            .folders
            .iter()
            .filter(|(_, inside)| inside.count(filter) > 0);
        let first = listed.next()?;
        listed.next().is_none().then_some(first)
    }
}

/// The files of one read as a tree under the session's folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileTree {
    root: Folder,
    /// Edited or created files in the whole list.
    pub changed: usize,
}

/// The part of `path` below `root`, ignoring the case of the drive and folders as Windows does.
fn below<'a>(path: &'a str, root: &str) -> Option<&'a str> {
    let root = root.trim_end_matches('/');
    if root.is_empty() {
        return None;
    }
    let head = path.get(..root.len())?;
    head.eq_ignore_ascii_case(root)
        .then(|| path.get(root.len()..)?.strip_prefix('/'))
        .flatten()
}

impl FileTree {
    /// Puts each file under the session folder, the scratchpad, or outside with the home folder
    /// written as `~`.
    pub fn build(files: &[FileTouch], folder: &str, home: &str) -> Self {
        let folder = folder.replace('\\', "/");
        let home = home.replace('\\', "/");
        let mut root = Folder::default();
        for (index, file) in files.iter().enumerate() {
            let path = file.path.replace('\\', "/");
            let lower = path.to_ascii_lowercase();
            let scratch = lower
                .find("/scratchpad/")
                .filter(|_| lower.contains("/temp/claude/"));
            let shown = if let Some(rest) = below(&path, &folder) {
                rest.to_string()
            } else if let Some(at) = scratch {
                format!("{SCRATCH}/{}", path.get(at + 12..).unwrap_or_default())
            } else if let Some(rest) = below(&path, &home) {
                format!("{OUTSIDE}/~/{rest}")
            } else if path.starts_with('/') || path.get(1..2) == Some(":") {
                format!("{OUTSIDE}/{path}")
            } else {
                path
            };
            let parts = shown
                .split('/')
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>();
            root.add(&parts, index);
        }
        root.count_up(files);
        let changed = files.iter().filter(|file| file.edits > 0).count();
        Self { root, changed }
    }

    /// The rows to draw: folders first, then files; folders with only one folder inside are
    /// written `a/b/c`. At most `limit` rows are made, and the rest are only counted.
    pub fn rows(&self, files: &[FileTouch], view: &Shown<'_>) -> Rows {
        let mut rows = Rows::default();
        self.root.list(files, view, ("", 0), &mut rows);
        rows
    }
}

/// What of the tree is listed.
#[derive(Debug, Clone, Copy)]
pub struct Shown<'a> {
    pub filter: FileFilter,
    /// The folders closed in the tree, by their key.
    pub closed: &'a BTreeSet<String>,
    /// The most rows to make.
    pub limit: usize,
}

/// One row of the Files card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Folder {
        /// What a press on it sends, and what `closed` holds.
        key: String,
        name: String,
        depth: u16,
        /// Listed files inside.
        count: usize,
        closed: bool,
    },
    File {
        name: String,
        depth: u16,
        /// The file's place in the inventory's list.
        index: usize,
    },
}

/// The rows of one draw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rows {
    pub rows: Vec<Row>,
    /// Rows left out because the limit was reached.
    pub hidden: usize,
}

impl Rows {
    fn push(&mut self, limit: usize, row: impl FnOnce() -> Row) {
        if self.rows.len() < limit {
            self.rows.push(row());
        } else {
            self.hidden += 1;
        }
    }
}

impl Folder {
    fn list(&self, files: &[FileTouch], view: &Shown<'_>, at: (&str, u16), rows: &mut Rows) {
        let (path, depth) = at;
        let filter = view.filter;
        for (name, mut inside) in &self.folders {
            if inside.count(filter) == 0 {
                continue;
            }
            let mut name = name.clone();
            while let Some((next, child)) = inside.only_folder(filter) {
                name = format!("{name}/{next}");
                inside = child;
            }
            let key = format!("{path}/{name}");
            let closed = view.closed.contains(&key);
            let count = inside.count(filter);
            rows.push(view.limit, || Row::Folder {
                key: key.clone(),
                name,
                depth,
                count,
                closed,
            });
            if !closed {
                inside.list(files, view, (&key, depth.saturating_add(1)), rows);
            }
        }
        if rows.rows.len() >= view.limit {
            rows.hidden += self.here(filter);
            return;
        }
        for (name, index) in &self.files {
            let listed = files.get(*index).is_some_and(|file| match filter {
                FileFilter::All => true,
                FileFilter::Changed => file.edits > 0,
                FileFilter::Read => file.edits == 0,
            });
            if listed {
                rows.push(view.limit, || Row::File {
                    name: name.clone(),
                    depth,
                    index: *index,
                });
            }
        }
    }
}

/// One read of a session's inventory with what the tab needs from it, made off the window's
/// thread so that taking it costs the window nothing that grows with the session.
#[derive(Debug, Clone, Default)]
pub struct InventoryRead {
    pub inventory: ChatInventory,
    /// The Files card's tree.
    pub tree: FileTree,
    /// What each row says now, to tell what moved since the read before.
    pub marks: HashMap<String, String>,
    /// The session's written plan, with its title.
    pub plan: Option<crate::plan_file::PlanDoc>,
}

impl InventoryRead {
    /// Prepares a read of the session started in `folder`.
    pub fn new(inventory: ChatInventory, folder: &str) -> Self {
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        Self {
            tree: FileTree::build(&inventory.files, folder, &home),
            plan: crate::plan_file::describe(&inventory.files, folder),
            marks: crate::panel::InChatUi::marks(&inventory),
            inventory,
        }
    }
}

impl From<ChatInventory> for InventoryRead {
    fn from(inventory: ChatInventory) -> Self {
        Self::new(inventory, "")
    }
}

#[cfg(test)]
mod tests {
    //! A session with thousands of files draws one page of rows, and counts the rest.

    use super::*;

    fn touch(path: String, edits: usize) -> FileTouch {
        FileTouch {
            path,
            reads: 1,
            edits,
            created: false,
            added: 0,
            removed: 0,
            last_at_ms: 0,
            by_helper: false,
            via_shell: false,
            seen_by_git: false,
        }
    }

    #[test]
    fn a_long_list_makes_one_page_of_rows_and_filters_like_the_full_tree() {
        let mut files = (0..9000)
            .map(|i| touch(format!("C:\\work\\src\\part{}\\file{i}.rs", i % 30), 0))
            .collect::<Vec<_>>();
        files.push(touch("C:/work/docs/guide/deep/plan.md".into(), 2));
        files.push(touch("C:/Users/me/notes.txt".into(), 0));
        let tree = FileTree::build(&files, "C:\\work", "C:\\Users\\me");
        assert_eq!(tree.changed, 1);
        let closed = BTreeSet::new();
        let shown = |filter, limit| Shown {
            filter,
            closed: &closed,
            limit,
        };
        let page = tree.rows(&files, &shown(FileFilter::All, PAGE));
        assert_eq!(page.rows.len(), PAGE);
        // Every row there is: 9,002 files, src and its 30 folders, the docs chain and the outside one.
        let every = 9002 + 31 + 1 + 1;
        assert_eq!(page.hidden, every - PAGE);
        let all = tree.rows(&files, &shown(FileFilter::All, usize::MAX));
        assert_eq!((all.rows.len(), all.hidden), (every, 0));
        assert_eq!(all.rows[..PAGE], page.rows[..]);

        let changed = tree.rows(&files, &shown(FileFilter::Changed, PAGE));
        let folder = Row::Folder {
            key: "/docs/guide/deep".into(),
            name: "docs/guide/deep".into(),
            depth: 0,
            count: 1,
            closed: false,
        };
        let file = Row::File {
            name: "plan.md".into(),
            depth: 1,
            index: 9000,
        };
        assert_eq!(changed.rows, vec![folder, file]);

        let closed = BTreeSet::from(["/src".to_string()]);
        let folded = tree.rows(
            &files,
            &Shown {
                filter: FileFilter::Read,
                closed: &closed,
                limit: PAGE,
            },
        );
        assert_eq!((folded.rows.len(), folded.hidden), (3, 0));
        assert!(
            matches!(&folded.rows[0], Row::Folder { name, .. } if name == "Outside this project/~")
        );
        assert!(matches!(
            &folded.rows[2],
            Row::Folder { name, count: 9000, closed: true, .. } if name == "src"
        ));
    }
}
