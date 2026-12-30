//! Saved task races: independent agent worktrees and read-only comparison data.

use crate::worktree_launch::{create_worktree, short_id};
use crate::worktree_picker::branch_name_problem;
use dawsha_git::run_git;
use dawsha_workspace::{remove_worktree_safely, SafeRemoveRequest, SessionStart, SessionWorktree};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const GIT_TIMEOUT: Duration = Duration::from_secs(15);

/// A saved race and the commit shared by all of its worktrees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RaceRecord {
    pub id: String,
    pub task: String,
    pub repo: String,
    pub start_commit: String,
    pub entries: Vec<RaceEntry>,
}

/// One agent's worktree and the facts used by the compare view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RaceEntry {
    pub agent: String,
    pub kind: RaceAgent,
    pub branch: String,
    pub folder: String,
    pub state: RaceState,
    pub failure: Option<String>,
    pub kept: bool,
    pub files_changed: Vec<String>,
    pub lines_added: u64,
    pub lines_removed: u64,
    pub checks_passed: Vec<String>,
    pub elapsed_seconds: Option<u64>,
    pub cost: Option<f64>,
}

/// The creation or session state of one entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RaceState {
    Starting,
    Running,
    Failed,
    Finished,
}

/// An agent that can take part in a race.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RaceAgent {
    Claude,
    Codex,
    Antigravity,
}

impl RaceAgent {
    /// The pane kind used by Dawsha's normal agent launcher.
    pub fn pane_kind(self) -> crate::pane::Kind {
        match self {
            Self::Claude => crate::pane::Kind::Claude,
            Self::Codex => crate::pane::Kind::Codex,
            Self::Antigravity => crate::pane::Kind::Antigravity,
        }
    }
}

/// A requested agent slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentSlot {
    pub name: String,
    pub kind: RaceAgent,
}

/// A launch request for a future caller to pass to the existing launcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RaceLaunchRequest {
    pub kind: RaceAgent,
    pub folder: String,
    pub task: String,
}

/// Builds one launch request without starting a program or sending the task.
pub fn launch_request(record: &RaceRecord, index: usize) -> Result<RaceLaunchRequest, String> {
    let Some(entry) = record.entries.get(index) else {
        return Err("That agent is not in this race.".into());
    };
    if entry.state != RaceState::Starting || entry.folder.is_empty() {
        return Err("That agent is not ready to start.".into());
    }
    Ok(RaceLaunchRequest {
        kind: entry.kind,
        folder: entry.folder.clone(),
        task: record.task.clone(),
    })
}

/// A cleanup row reports the folder and the guarded result of a dry run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupRow {
    pub folder: String,
    pub safe: bool,
    pub reason: Option<String>,
}

/// A record file stored in Dawsha's native data folder.
pub fn record_path(id: &str) -> Result<PathBuf, String> {
    if !safe_component(id) {
        return Err("That race id is not valid.".into());
    }
    Ok(dawsha_supervisor::paths::data_dir()
        .join("races")
        .join(format!("{id}.json")))
}

/// Writes the saved record, creating only its own data folder.
pub fn save(record: &RaceRecord, path: &Path) -> Result<(), String> {
    if !safe_local_path(path) {
        return Err("The race file must be in a local folder.".into());
    }
    let text = serde_json::to_vec_pretty(record)
        .map_err(|error| format!("Could not save the race: {error}"))?;
    let parent = path
        .parent()
        .ok_or_else(|| "The race file has no folder.".to_string())?;
    std::fs::create_dir_all(parent).map_err(|error| format!("Could not save the race: {error}"))?;
    std::fs::write(path, text).map_err(|error| format!("Could not save the race: {error}"))
}

/// Saves a race under its id in the native data folder.
pub fn save_record(record: &RaceRecord) -> Result<(), String> {
    save(record, &record_path(&record.id)?)
}

/// Loads a saved race record.
pub fn load(path: &Path) -> Result<RaceRecord, String> {
    if !safe_local_path(path) {
        return Err("The race file must be in a local folder.".into());
    }
    let text = std::fs::read(path).map_err(|error| format!("Could not read the race: {error}"))?;
    serde_json::from_slice(&text).map_err(|error| format!("The saved race is not valid: {error}"))
}

/// Loads a race by id from the native data folder.
pub fn load_record(id: &str) -> Result<RaceRecord, String> {
    load(&record_path(id)?)
}

/// Makes a short branch prefix from task words and validates it with the existing branch rules.
pub fn branch_prefix(task: &str) -> String {
    let words: Vec<String> = task
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(5)
        .map(|word| {
            word.chars()
                .take(12)
                .collect::<String>()
                .to_ascii_lowercase()
        })
        .collect();
    let joined = words.join("-");
    let prefix = if joined.is_empty() { "task" } else { &joined };
    if branch_name_problem(prefix).is_none() {
        prefix.to_string()
    } else {
        "task".into()
    }
}

/// Creates one independent worktree per slot. A failed slot is recorded while later slots continue.
pub fn create_entries(
    repo: &str,
    task: &str,
    slots: &[AgentSlot],
    start_commit: &str,
) -> Result<Vec<RaceEntry>, String> {
    if !(2..=3).contains(&slots.len()) {
        return Err("A race needs two or three agents.".into());
    }
    let start_commit = resolve_start(repo, start_commit)?;
    Ok(slots
        .iter()
        .enumerate()
        .map(|(index, slot)| create_entry(repo, task, slot, index, &start_commit))
        .collect())
}

/// Creates and saves a race one agent at a time so earlier results survive a restart.
pub fn create_saved_race(
    id: String,
    repo: &str,
    task: &str,
    slots: &[AgentSlot],
    start_commit: &str,
) -> Result<RaceRecord, String> {
    if !(2..=3).contains(&slots.len()) {
        return Err("A race needs two or three agents.".into());
    }
    if !safe_component(&id) {
        return Err("The race id or shared starting commit is not valid.".into());
    }
    let start_commit = resolve_start(repo, start_commit)?;
    let root = dawsha_git::repo_root(repo)
        .ok_or_else(|| "Could not find the project's git folder.".to_string())?;
    let prefix = branch_prefix(task);
    let planned: Vec<(String, String, String)> = slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let short = format!("{}{:x}", short_id(SystemTime::now()), index);
            let label = format!("item-{}-{prefix}", index + 1);
            let (folder, branch) =
                dawsha_workspace::preset_worktree_names(&root, &short, Some(&label));
            (short, folder, branch)
        })
        .collect();
    let mut record = RaceRecord {
        id,
        task: task.to_string(),
        repo: root,
        start_commit: start_commit.clone(),
        entries: slots
            .iter()
            .zip(&planned)
            .map(|(slot, (_, folder, branch))| RaceEntry {
                agent: slot.name.clone(),
                kind: slot.kind,
                branch: branch.clone(),
                folder: folder.clone(),
                state: RaceState::Starting,
                failure: None,
                kept: false,
                files_changed: Vec::new(),
                lines_added: 0,
                lines_removed: 0,
                checks_passed: Vec::new(),
                elapsed_seconds: None,
                cost: None,
            })
            .collect(),
    };
    save_record(&record)?;
    for (index, (slot, (short, _, branch))) in slots.iter().zip(planned).enumerate() {
        let label = format!("item-{}-{prefix}", index + 1);
        let start = SessionStart {
            commit: start_commit.clone(),
            branch_label: label,
        };
        let result = create_worktree(repo, &short, Some(&start));
        record.entries[index] = from_creation(slot, branch, result);
        save_record(&record)?;
    }
    Ok(record)
}

fn resolve_start(repo: &str, start_commit: &str) -> Result<String, String> {
    if !valid_start_commit(start_commit) || !local_folder(repo) {
        return Err("The project folder or shared starting commit is not valid.".into());
    }
    let spec = format!("{start_commit}^{{commit}}");
    let output = run_git(
        Path::new(repo),
        &["rev-parse", "--verify", &spec],
        GIT_TIMEOUT,
    )?;
    let commit = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || !valid_commit(&commit) {
        return Err("The shared starting commit could not be read.".into());
    }
    Ok(commit)
}

fn create_entry(
    repo: &str,
    task: &str,
    slot: &AgentSlot,
    index: usize,
    start_commit: &str,
) -> RaceEntry {
    let short = format!("{}{:x}", short_id(SystemTime::now()), index);
    let label = format!("item-{}-{}", index + 1, branch_prefix(task));
    let branch = format!("preset/{label}-{short}");
    if branch_name_problem(&label).is_some() || !local_folder(repo) {
        return failed(
            slot,
            branch,
            "The project folder or branch name is not valid.",
        );
    }
    let start = SessionStart {
        commit: start_commit.to_string(),
        branch_label: label,
    };
    from_creation(slot, branch, create_worktree(repo, &short, Some(&start)))
}

fn from_creation(
    slot: &AgentSlot,
    branch: String,
    result: Result<SessionWorktree, String>,
) -> RaceEntry {
    match result {
        Ok(tree) => entry(slot, tree),
        Err(failure) => failed(slot, branch, &failure),
    }
}

fn failed(slot: &AgentSlot, branch: String, reason: &str) -> RaceEntry {
    RaceEntry {
        agent: slot.name.clone(),
        kind: slot.kind,
        branch,
        folder: String::new(),
        state: RaceState::Failed,
        failure: Some(reason.to_string()),
        kept: false,
        files_changed: Vec::new(),
        lines_added: 0,
        lines_removed: 0,
        checks_passed: Vec::new(),
        elapsed_seconds: None,
        cost: None,
    }
}

fn local_folder(folder: &str) -> bool {
    let path = Path::new(folder);
    dawsha_core::local_path::is_local(path)
        && dawsha_core::local_path::stays_local(path)
        && path.is_dir()
}

fn entry(slot: &AgentSlot, tree: SessionWorktree) -> RaceEntry {
    RaceEntry {
        agent: slot.name.clone(),
        kind: slot.kind,
        branch: tree.branch,
        folder: tree.path,
        state: RaceState::Starting,
        failure: None,
        kept: false,
        files_changed: Vec::new(),
        lines_added: 0,
        lines_removed: 0,
        checks_passed: Vec::new(),
        elapsed_seconds: None,
        cost: None,
    }
}

/// Reads changed files and line counts against the common starting commit.
pub fn diff_stats(
    entry: &RaceEntry,
    start_commit: &str,
) -> Result<(Vec<String>, u64, u64), String> {
    if !valid_commit(start_commit) {
        return Err("The shared starting commit is not valid.".into());
    }
    let folder = Path::new(&entry.folder);
    if !local_folder(&entry.folder) {
        return Err("The worktree folder is not a local folder.".into());
    }
    let files = run_git(folder, &["diff", "--name-only", start_commit], GIT_TIMEOUT)
        .map_err(|error| error.to_string())?;
    if !files.status.success() {
        return Err("Could not read changed files.".into());
    }
    let stats = run_git(folder, &["diff", "--numstat", start_commit], GIT_TIMEOUT)
        .map_err(|error| error.to_string())?;
    if !stats.status.success() {
        return Err("Could not read changed line counts.".into());
    }
    let mut changed: Vec<String> = String::from_utf8_lossy(&files.stdout)
        .lines()
        .map(str::to_owned)
        .collect();
    let (mut added, mut removed) = (0_u64, 0_u64);
    for line in String::from_utf8_lossy(&stats.stdout).lines() {
        let mut columns = line.split('\t');
        let plus = columns
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        let minus = columns
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        added += plus;
        removed += minus;
    }
    let (untracked_files, untracked_added) = untracked_stats(folder)?;
    changed.extend(untracked_files);
    Ok((changed, added + untracked_added, removed))
}

fn untracked_stats(folder: &Path) -> Result<(Vec<String>, u64), String> {
    let untracked = run_git(
        folder,
        &["ls-files", "--others", "--exclude-standard", "-z"],
        GIT_TIMEOUT,
    )
    .map_err(|error| error.to_string())?;
    if !untracked.status.success() {
        return Err("Could not read untracked files.".into());
    }
    let mut changed = Vec::new();
    let mut added = 0;
    for raw in untracked
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        let relative = String::from_utf8_lossy(raw).into_owned();
        let relative_path = Path::new(&relative);
        if relative_path.is_absolute()
            || relative_path
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err("Git returned an invalid worktree path.".into());
        }
        let file = folder.join(relative_path);
        if !safe_local_path(&file) {
            return Err("An untracked file is not local.".into());
        }
        let bytes = std::fs::read(&file)
            .map_err(|error| format!("Could not read an untracked file: {error}"))?;
        let binary = bytes.contains(&0);
        let lines = if binary {
            0
        } else {
            String::from_utf8_lossy(&bytes).lines().count() as u64
        };
        added += lines;
        changed.push(relative);
    }
    Ok((changed, added))
}

/// Checks every candidate for dirty or unpushed work without removing anything.
pub fn cleanup_rows(repo: &str, entries: &[RaceEntry]) -> Vec<CleanupRow> {
    entries
        .iter()
        .filter(|entry| !entry.kept && !entry.folder.is_empty())
        .map(|entry| {
            if !local_folder(repo) || !local_folder(&entry.folder) {
                return CleanupRow {
                    folder: entry.folder.clone(),
                    safe: false,
                    reason: Some(
                        "The project or worktree folder is not local or cannot be opened.".into(),
                    ),
                };
            }
            let request = SafeRemoveRequest {
                repo: repo.to_string(),
                path: entry.folder.clone(),
                branch: entry.branch.clone(),
                head_sha: None,
                strict: false,
                dry_run: true,
            };
            match remove_worktree_safely(&request) {
                Ok(()) => CleanupRow {
                    folder: entry.folder.clone(),
                    safe: true,
                    reason: None,
                },
                Err(reason) => CleanupRow {
                    folder: entry.folder.clone(),
                    safe: false,
                    reason: Some(reason),
                },
            }
        })
        .collect()
}

/// Marks a chosen result without merging or changing any worktree.
pub fn keep_one(record: &mut RaceRecord, index: usize) -> Result<(), String> {
    let Some(entry) = record.entries.get_mut(index) else {
        return Err("That result is not in this race.".into());
    };
    entry.kept = true;
    Ok(())
}

fn safe_component(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn safe_local_path(path: &Path) -> bool {
    dawsha_core::local_path::is_local(path) && dawsha_core::local_path::stays_local(path)
}

fn valid_start_commit(commit: &str) -> bool {
    commit == "HEAD" || valid_commit(commit)
}

fn valid_commit(commit: &str) -> bool {
    (40..=64).contains(&commit.len()) && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_words_make_a_valid_branch_prefix() {
        assert_eq!(branch_prefix("Add small side chat!"), "add-small-side-chat");
        assert!(
            branch_name_problem(&format!("item-1-{}", branch_prefix("Add small side chat!")))
                .is_none()
        );
    }

    #[test]
    fn a_failed_worktree_does_not_stop_later_slots() {
        let failed_slot = AgentSlot {
            name: "A".into(),
            kind: RaceAgent::Claude,
        };
        let good_slot = AgentSlot {
            name: "B".into(),
            kind: RaceAgent::Codex,
        };
        let failed = from_creation(
            &failed_slot,
            "preset/task-a".into(),
            Err("setup failed".into()),
        );
        let good = from_creation(
            &good_slot,
            "preset/task-b".into(),
            Ok(SessionWorktree {
                path: "C:/safe/worktree".into(),
                branch: "preset/task-b".into(),
                warning: None,
            }),
        );
        assert_eq!(failed.state, RaceState::Failed);
        assert_eq!(failed.failure.as_deref(), Some("setup failed"));
        assert_eq!(good.state, RaceState::Starting);
        assert_eq!(good.kind.pane_kind(), crate::pane::Kind::Codex);
    }

    #[test]
    fn dirty_folder_is_refused_by_cleanup_check() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let root = std::env::temp_dir().join(format!(
            "dawsha-race-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let tree = root.join("tree");
        fs::create_dir_all(&root).expect("temporary repo folder");
        let git = |folder: &Path, args: &[&str]| {
            let result = dawsha_git::run_git(folder, args, Duration::from_secs(15))
                .expect("local git command");
            assert!(result.status.success(), "git command failed");
        };
        git(&root, &["init", "-b", "main"]);
        git(&root, &["config", "user.name", "Dawsha Test"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        fs::write(root.join("base.txt"), "base").expect("base file");
        git(&root, &["add", "base.txt"]);
        git(&root, &["commit", "-m", "base"]);
        git(
            &root,
            &[
                "worktree",
                "add",
                "-b",
                "race/test",
                tree.to_str().expect("temp path"),
                "HEAD",
            ],
        );
        fs::write(tree.join("base.txt"), "changed").expect("dirty file");
        let entry = RaceEntry {
            agent: "A".into(),
            kind: RaceAgent::Claude,
            branch: "race/test".into(),
            folder: tree.to_string_lossy().into_owned(),
            state: RaceState::Finished,
            failure: None,
            kept: false,
            files_changed: Vec::new(),
            lines_added: 0,
            lines_removed: 0,
            checks_passed: Vec::new(),
            elapsed_seconds: None,
            cost: None,
        };
        let rows = cleanup_rows(root.to_str().expect("temp path"), &[entry]);
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].safe);
        git(
            &root,
            &[
                "worktree",
                "remove",
                "--force",
                tree.to_str().expect("temp path"),
            ],
        );
        fs::remove_dir_all(root).expect("remove test folder");
    }
}
