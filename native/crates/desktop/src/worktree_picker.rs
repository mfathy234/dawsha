//! The branch choice of "In a new worktree": the local branches of the folder filtered by what is typed, and the rule a new
//! branch name must meet. Pure apart from reading the branch list.

use crate::worktree_setup::Account;
use dawsha_git::read_head_branch;
use dawsha_workspace::list_existing_branches;
use std::path::Path;

/// One row of the picker: a local branch, or the name typed when it is not a branch yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickRow {
    Existing {
        name: String,
        current: bool,
        remote: bool,
    },
    New(String),
}

impl PickRow {
    /// The branch name the row stands for.
    pub fn name(&self) -> &str {
        match self {
            PickRow::Existing { name, .. } | PickRow::New(name) => name,
        }
    }
}

/// The branches of a folder and the one checked out there, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchList {
    /// Local branches in the folder.
    pub branches: Vec<String>,
    /// Remote tracking branches, named `remote/branch`.
    pub remotes: Vec<String>,
    /// The branch checked out in the folder, if it has a named branch.
    pub current: Option<String>,
}

/// The branch picker of "In a new worktree", open while the person chooses a branch or types a new name.
#[derive(Clone, Debug)]
pub struct BranchPicker {
    /// The launcher that starts the agent once the worktree is made.
    pub index: usize,
    /// The Claude account it starts on.
    pub account: Account,
    /// The folder whose branches are listed.
    pub folder: String,
    /// The branches read when the picker opened.
    pub list: BranchList,
    /// What the person has typed.
    pub query: String,
}

/// A message of the branch picker and of the worktree it starts.
#[derive(Clone, Debug)]
pub enum BranchMsg {
    Listed {
        index: usize,
        account: Account,
        folder: String,
        result: Result<BranchList, String>,
    },
    Query(String),
    Pick(PickRow),
    /// Makes the worktree on the selected branch itself.
    UseExisting(PickRow),
    Cancel,
}

/// Why a typed name cannot be a branch, or None when it can. The rules follow git's own check for branch names.
pub fn branch_name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("Type a branch name.");
    }
    let bad_edge =
        name.starts_with(['-', '/', '.']) || name.ends_with(['/', '.']) || name.ends_with(".lock");
    let bad_text = name.contains("..") || name.contains("//") || name.contains("@{") || name == "@";
    let bad_char = name.chars().any(|c| {
        c.is_control() || c.is_whitespace() || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
    });
    (bad_edge || bad_text || bad_char).then_some("That is not a valid branch name.")
}

/// The rows for a query: the branches that contain it (ignoring case), then the query itself as a new branch when it is a
/// valid name that is not a branch yet. An empty query lists every branch.
pub fn pick_rows(list: &BranchList, query: &str) -> Vec<PickRow> {
    let typed = query.trim();
    let needle = typed.to_lowercase();
    let mut rows: Vec<PickRow> = list
        .branches
        .iter()
        .filter(|name| name.to_lowercase().contains(&needle))
        .map(|name| PickRow::Existing {
            name: name.clone(),
            current: list.current.as_deref() == Some(name.as_str()),
            remote: false,
        })
        .collect();
    rows.extend(
        list.remotes
            .iter()
            .filter(|name| name.to_lowercase().contains(&needle))
            .map(|name| PickRow::Existing {
                name: name.clone(),
                current: false,
                remote: true,
            }),
    );
    let is_branch = list
        .branches
        .iter()
        .chain(&list.remotes)
        .any(|name| name == typed);
    if !typed.is_empty() && !is_branch && branch_name_problem(typed).is_none() {
        rows.push(PickRow::New(typed.to_string()));
    }
    rows
}

/// Reads the local branches and the checked-out branch of a folder. The error is a sentence for the user.
pub fn list_branches(folder: &str) -> Result<BranchList, String> {
    let entries = list_existing_branches(folder)?;
    let branches = entries
        .iter()
        .filter(|branch| branch.remote.is_none())
        .map(|branch| branch.name.clone())
        .collect();
    let remotes = entries
        .iter()
        .filter(|branch| branch.remote.is_some())
        .map(|branch| branch.name.clone())
        .collect();
    Ok(BranchList {
        branches,
        remotes,
        current: read_head_branch(Path::new(folder)),
    })
}
