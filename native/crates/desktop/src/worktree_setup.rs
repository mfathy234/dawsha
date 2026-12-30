//! The setup command of a folder, which runs in each new worktree before its agent starts, and the registry of worktrees
//! still waiting for it. The registry is saved in the native data folder, so a worktree survives a restart.

use crate::settings::Settings;
use dawsha_workspace::{
    PendingWorktreeSetup, PendingWorktrees, PersistPending, SetupCommand, WorktreeStore,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The file that holds the pending worktrees, next to the settings file.
pub const PENDING_FILE: &str = "pending-worktrees.json";

/// The Claude account a start uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Account {
    /// The one the resumed conversation ran on last, else the main one.
    #[default]
    Kept,
    /// The same as another session's: its own account, or None for the main one.
    Same(Option<String>),
    /// This saved account, which gets its folder now if it has none.
    Own(String),
}

/// How one launch differs from the settings, as the dialog that asked for it chose.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Opening {
    /// Whether the session opens as a chat; None follows the settings.
    pub chat: Option<bool>,
    /// Full access for this launch only.
    pub full_access: bool,
    /// Never add the full access flag: the session takes over from one that did not have it.
    pub capped: bool,
    /// Do not add Dawsha MCP servers, hooks or agent control to a read-only copy.
    pub read_only: bool,
    /// The Claude account it runs on.
    pub account: Account,
}

/// A setup command running in a worktree, and the agent that starts there once it succeeds. The command's script is removed
/// when this is dropped, so it is kept until the setup pane has ended.
pub struct SetupRun {
    /// How the agent opens once the setup succeeds.
    pub opening: Opening,
    /// The worktree folder the setup runs in.
    pub cwd: String,
    /// The launcher the agent starts with once the setup succeeds.
    pub index: usize,
    /// The prompt the agent opens with, when the session came from a work item.
    pub prompt: Option<String>,
    /// The setup command; its script is removed when the run is dropped.
    pub command: SetupCommand,
    /// Whether the setup pane has been seen, so a pane that never appears is not taken for a closed one.
    pub seen: bool,
    /// Whether this setup failed and is waiting for the person to retry it.
    pub failed: bool,
    /// The failed session to ignore while its retry pane is being created.
    pub ignored_session: Option<dawsha_core::ids::SessionId>,
}

/// The setup command configured for a folder, when it has a non-blank one.
pub fn command_for<'a>(settings: &'a Settings, folder: &str) -> Option<&'a str> {
    settings
        .worktree_setup
        .get(folder)
        .map(String::as_str)
        .filter(|command| !command.trim().is_empty())
}

/// Whether a setup pane has finished: None while it runs, Some(true) when it exited with 0, Some(false) when it failed.
pub fn setup_result(exit: Option<Option<i32>>) -> Option<bool> {
    exit.map(|code| code == Some(0))
}

/// Where the pending registry is saved.
pub fn pending_path() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join(PENDING_FILE)
}

/// The saved registry; a missing or unreadable file holds nothing, and malformed entries are skipped.
pub fn load_pending(path: &Path) -> Vec<PendingWorktreeSetup> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            Some(PendingWorktreeSetup {
                path: item.get("path")?.as_str()?.to_string(),
                repo: item.get("repo")?.as_str()?.to_string(),
                launch: None,
            })
        })
        .collect()
}

/// The registry as JSON: one object per checkout with its path and repository.
pub fn pending_json(entries: &[PendingWorktreeSetup]) -> String {
    let items: Vec<Value> = entries
        .iter()
        .map(|entry| json!({ "path": entry.path, "repo": entry.repo }))
        .collect();
    serde_json::to_string_pretty(&Value::Array(items)).unwrap_or_default()
}

fn save_pending(path: &Path, entries: &[PendingWorktreeSetup]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    std::fs::write(path, pending_json(entries)).map_err(|error| error.to_string())
}

/// A worktree store whose pending registry starts from the saved file and is saved after every change.
pub fn store_at(path: PathBuf) -> WorktreeStore {
    let initial = load_pending(&path);
    let persist: PersistPending = Box::new(move |entries| {
        if let Err(error) = save_pending(&path, entries) {
            eprintln!("Could not save the pending worktrees: {error}");
        }
    });
    WorktreeStore::new(PendingWorktrees::new(initial, persist))
}

/// Forgets a checkout whose setup finished, and saves the registry.
pub fn forget_pending(folder: &str) {
    let mut store = store_at(pending_path());
    store.pending.complete(folder);
}
