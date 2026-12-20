//! Worktrees waiting for their setup: the registry of checkouts whose first session has not started yet, kept across restarts.

use dawsha_git::{fold_case, real_path};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 500;
const MAX_PATH_CHARS: usize = 32_768;
const MAX_TEXT_CHARS: usize = 100_000;
const AGENTS: [&str; 4] = ["claude", "codex", "agy", "shell"];

/// The first launch a pending worktree should start with, once its setup has finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSetupLaunch {
    pub agent: String,
    pub prompt: Option<String>,
    pub initial_input: Option<String>,
    pub command: Option<String>,
    pub full_access: Option<bool>,
}

/// One checkout waiting for its setup, with the repository it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingWorktreeSetup {
    pub path: String,
    pub repo: String,
    pub launch: Option<PendingSetupLaunch>,
}

fn is_absolute_text(value: &str) -> bool {
    let bytes = value.as_bytes();
    let drive = matches!(bytes, [letter, b':', separator, ..] if letter.is_ascii_alphabetic() && (*separator == b'\\' || *separator == b'/'));
    drive || value.starts_with("\\\\") || value.starts_with('/')
}

fn valid_absolute(value: &str) -> bool {
    value.chars().count() <= MAX_PATH_CHARS && !value.contains('\0') && is_absolute_text(value)
}

fn kept_text(value: Option<String>) -> Option<String> {
    value
        .filter(|text| !text.contains('\0'))
        .map(|text| text.chars().take(MAX_TEXT_CHARS).collect())
}

fn sanitize_launch(launch: PendingSetupLaunch) -> Option<PendingSetupLaunch> {
    if !AGENTS.contains(&launch.agent.as_str()) {
        return None;
    }
    Some(PendingSetupLaunch {
        agent: launch.agent,
        prompt: kept_text(launch.prompt),
        initial_input: kept_text(launch.initial_input),
        command: kept_text(launch.command),
        full_access: launch.full_access,
    })
}

/// Keeps only well-formed entries: absolute paths without NUL, one per folder, at most 500. Launches keep known agents and bounded text.
pub fn sanitize_pending_worktrees(entries: Vec<PendingWorktreeSetup>) -> Vec<PendingWorktreeSetup> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut kept = Vec::new();
    for entry in entries {
        if !valid_absolute(&entry.path) || !valid_absolute(&entry.repo) {
            continue;
        }
        let key = folder_key_text(&entry.path);
        if !seen.insert(key) {
            continue;
        }
        let launch = entry.launch.and_then(sanitize_launch);
        kept.push(PendingWorktreeSetup {
            path: entry.path,
            repo: entry.repo,
            launch,
        });
        if kept.len() == MAX_ENTRIES {
            break;
        }
    }
    kept
}

fn folder_key_text(path: &str) -> String {
    if path.starts_with("\\\\") || path.as_bytes().get(1) == Some(&b':') {
        path.replace('/', "\\").to_lowercase()
    } else {
        path.to_string()
    }
}

/// The identity of a folder: its real path, case-folded on Windows, or the lexical path when it does not exist.
fn key(folder: &Path) -> PathBuf {
    let full = real_path(folder).unwrap_or_else(|| folder.to_path_buf());
    fold_case(&full)
}

/// Receives the full pending list after every change, so it can be saved.
pub type PersistPending = Box<dyn Fn(&[PendingWorktreeSetup]) + Send>;

/// The pending checkouts and which of them a setup run has claimed. Every change is handed to `persist`.
pub struct PendingWorktrees {
    entries: Vec<(PathBuf, PendingWorktreeSetup)>,
    claimed: HashSet<PathBuf>,
    persist: PersistPending,
}

impl std::fmt::Debug for PendingWorktrees {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PendingWorktrees")
            .field("entries", &self.entries.len())
            .field("claimed", &self.claimed.len())
            .finish()
    }
}

impl PendingWorktrees {
    /// A registry seeded with the saved entries; `persist` receives the full list after every change.
    pub fn new(initial: Vec<PendingWorktreeSetup>, persist: PersistPending) -> Self {
        let entries = sanitize_pending_worktrees(initial)
            .into_iter()
            .map(|entry| (key(Path::new(&entry.path)), entry))
            .collect();
        Self {
            entries,
            claimed: HashSet::new(),
            persist,
        }
    }

    fn save(&self) {
        let snapshot: Vec<PendingWorktreeSetup> = self
            .entries
            .iter()
            .map(|(_, entry)| entry.clone())
            .collect();
        (self.persist)(&snapshot);
    }

    /// Registers a checkout that trusted worktree creation has just made, after its local files were copied.
    pub fn register(&mut self, folder: &str, repo: &str) {
        let id = key(Path::new(folder));
        self.entries.retain(|(existing, _)| *existing != id);
        self.entries.push((
            id.clone(),
            PendingWorktreeSetup {
                path: folder.to_string(),
                repo: repo.to_string(),
                launch: None,
            },
        ));
        self.claimed.remove(&id);
        self.save();
    }

    /// Hands a pending checkout to one setup run. A second claim, before release, gets nothing.
    pub fn claim(&mut self, folder: &str) -> Option<PendingWorktreeSetup> {
        let id = key(Path::new(folder));
        if self.claimed.contains(&id) {
            return None;
        }
        let entry = self
            .entries
            .iter()
            .find(|(existing, _)| *existing == id)
            .map(|(_, entry)| entry.clone());
        if entry.is_some() {
            self.claimed.insert(id);
        }
        entry
    }

    /// Records the first launch to start once the setup has finished.
    pub fn remember_launch(&mut self, folder: &str, launch: PendingSetupLaunch) {
        let id = key(Path::new(folder));
        let mut changed = false;
        for (existing, entry) in self.entries.iter_mut() {
            if *existing == id {
                entry.launch = Some(launch.clone());
                changed = true;
            }
        }
        if changed {
            self.save();
        }
    }

    /// Lets another run claim the checkout again, for example after its setup failed.
    pub fn release(&mut self, folder: &str) {
        self.claimed.remove(&key(Path::new(folder)));
    }

    /// Whether a checkout is still waiting for its setup.
    pub fn has(&self, folder: &str) -> bool {
        let id = key(Path::new(folder));
        self.entries.iter().any(|(existing, _)| *existing == id)
    }

    /// Forgets a checkout whose setup finished.
    pub fn complete(&mut self, folder: &str) {
        let id = key(Path::new(folder));
        self.entries.retain(|(existing, _)| *existing != id);
        self.claimed.remove(&id);
        self.save();
    }
}
