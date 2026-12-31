//! Saved task races: independent agent worktrees and read-only comparison data.

use crate::worktree_launch::{create_worktree, short_id};
use crate::worktree_picker::branch_name_problem;
use dawsha_git::run_git;
use dawsha_workspace::{SessionStart, SessionWorktree};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const GIT_TIMEOUT: Duration = Duration::from_secs(15);

mod cleanup;
pub use cleanup::{cleanup_rows, remove_others, CleanupRow};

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
    pub kind: crate::pane::Kind,
    #[serde(default)]
    pub model: Option<String>,
    pub branch: String,
    pub folder: String,
    pub state: RaceState,
    #[serde(default)]
    pub worked: bool,
    pub failure: Option<String>,
    pub kept: bool,
    /// When its agent started, in milliseconds since 1970.
    #[serde(default)]
    pub started_at: Option<i64>,
    /// When it last stopped working.
    #[serde(default)]
    pub finished_at: Option<i64>,
    /// What the session has cost so far, when its agent reports it.
    #[serde(default)]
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

/// A requested agent slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentSlot {
    pub name: String,
    pub kind: crate::pane::Kind,
    pub model: Option<String>,
}

/// Changed files and line totals for one worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffStats {
    pub files: Vec<String>,
    pub lines_added: u64,
    pub lines_removed: u64,
    pub more: bool,
}

struct EntryStart<'a> {
    repo: &'a str,
    slot: &'a AgentSlot,
    short: &'a str,
    commit: &'a str,
    index: usize,
    prefix: &'a str,
    planned_folder: &'a str,
    branch: String,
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
    let text = serde_json::to_vec_pretty(&SavedRace { version: 1, record })
        .map_err(|error| format!("Could not save the race: {error}"))?;
    let parent = path
        .parent()
        .ok_or_else(|| "The race file has no folder.".to_string())?;
    if path.exists() {
        load(path)?;
    }
    std::fs::create_dir_all(parent).map_err(|error| format!("Could not save the race: {error}"))?;
    dawsha_store::write_atomic(path, &text)
        .map_err(|error| format!("Could not save the race: {error}"))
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
    let bytes = std::fs::read(path).map_err(|error| format!("Could not read the race: {error}"))?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| damaged(path))?;
    let version = value
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(|| damaged(path))?;
    if version != 1 {
        return Err(damaged(path));
    }
    serde_json::from_value(value.get("record").cloned().ok_or_else(|| damaged(path))?)
        .map_err(|_| damaged(path))
}

#[derive(Serialize)]
struct SavedRace<'a> {
    version: u64,
    record: &'a RaceRecord,
}

fn damaged(path: &Path) -> String {
    let mut suffix = 0_u32;
    let aside = loop {
        let extension = if suffix == 0 {
            "json.damaged".to_string()
        } else {
            format!("json.damaged-{suffix}")
        };
        let candidate = path.with_extension(extension);
        if !candidate.exists() {
            break candidate;
        }
        suffix = suffix.saturating_add(1);
    };
    if std::fs::rename(path, &aside).is_ok() {
        "The saved race was damaged or newer and was kept aside.".into()
    } else {
        "The saved race was damaged or newer and could not be kept aside.".into()
    }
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
    if slots
        .iter()
        .any(|slot| slot.kind == crate::pane::Kind::Shell)
    {
        return Err("A shell cannot take part in a race.".into());
    }
    if !safe_component(&id) {
        return Err("The race id or shared starting commit is not valid.".into());
    }
    let start_commit = resolve_start(repo, start_commit)?;
    let root = dawsha_git::repo_root(repo)
        .ok_or_else(|| "Could not find the project's git folder.".to_string())?;
    let prefix = branch_prefix(task);
    let planned = plan_entries(&root, &prefix, slots);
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
                model: slot.model.clone(),
                branch: branch.clone(),
                folder: folder.clone(),
                state: RaceState::Starting,
                worked: false,
                failure: None,
                kept: false,
                started_at: None,
                finished_at: None,
                cost: None,
            })
            .collect(),
    };
    save_record(&record)?;
    for (index, (slot, (short, folder, branch))) in slots.iter().zip(planned).enumerate() {
        record.entries[index] = start_entry(EntryStart {
            repo,
            slot,
            short: &short,
            commit: &start_commit,
            index,
            prefix: &prefix,
            planned_folder: &folder,
            branch,
        });
        save_record(&record)?;
    }
    Ok(record)
}

fn plan_entries(root: &str, prefix: &str, slots: &[AgentSlot]) -> Vec<(String, String, String)> {
    slots
        .iter()
        .enumerate()
        .map(|(index, _)| {
            let short = format!("{}{:x}", short_id(SystemTime::now()), index);
            let label = format!("item-{}-{prefix}", index + 1);
            let (folder, branch) =
                dawsha_workspace::preset_worktree_names(root, &short, Some(&label));
            (short, folder, branch)
        })
        .collect()
}

fn start_entry(start: EntryStart<'_>) -> RaceEntry {
    let session_start = SessionStart {
        commit: start.commit.to_string(),
        branch_label: format!("item-{}-{}", start.index + 1, start.prefix),
    };
    match create_worktree(start.repo, start.short, Some(&session_start)) {
        Ok(tree) => entry(start.slot, tree),
        Err(reason) => {
            let mut failed = failed(start.slot, start.branch, &reason);
            if Path::new(start.planned_folder).exists() {
                failed.folder = start.planned_folder.to_string();
            }
            failed
        }
    }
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

fn failed(slot: &AgentSlot, branch: String, reason: &str) -> RaceEntry {
    RaceEntry {
        agent: slot.name.clone(),
        kind: slot.kind,
        model: slot.model.clone(),
        branch,
        folder: String::new(),
        state: RaceState::Failed,
        worked: false,
        failure: Some(reason.to_string()),
        kept: false,
        started_at: None,
        finished_at: None,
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
        model: slot.model.clone(),
        branch: tree.branch,
        folder: tree.path,
        state: RaceState::Starting,
        worked: false,
        failure: None,
        kept: false,
        started_at: None,
        finished_at: None,
        cost: None,
    }
}

/// Reads changed files and line counts against the common starting commit.
pub fn diff_stats(entry: &RaceEntry, start_commit: &str) -> Result<DiffStats, String> {
    if !valid_commit(start_commit) {
        return Err("The shared starting commit is not valid.".into());
    }
    let folder = Path::new(&entry.folder);
    if !local_folder(&entry.folder) {
        return Err("The worktree folder is not a local folder.".into());
    }
    let files = run_git(
        folder,
        &["diff", "--name-only", "-z", "--find-renames", start_commit],
        GIT_TIMEOUT,
    )
    .map_err(|error| error.to_string())?;
    if !files.status.success() {
        return Err("Could not read changed files.".into());
    }
    let stats = run_git(
        folder,
        &["diff", "--numstat", "-z", "--find-renames", start_commit],
        GIT_TIMEOUT,
    )
    .map_err(|error| error.to_string())?;
    if !stats.status.success() {
        return Err("Could not read changed line counts.".into());
    }
    let mut changed: Vec<String> = nul_paths(&files.stdout);
    let (added, removed) = parse_numstat(&stats.stdout)?;
    let untracked = untracked_stats(folder)?;
    changed.extend(untracked.files);
    Ok(DiffStats {
        files: changed,
        lines_added: added.saturating_add(untracked.lines_added),
        lines_removed: removed,
        more: untracked.more,
    })
}

fn nul_paths(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect()
}

fn parse_numstat(bytes: &[u8]) -> Result<(u64, u64), String> {
    let mut parts = bytes.split(|byte| *byte == 0);
    let (mut added, mut removed) = (0_u64, 0_u64);
    while let Some(row) = parts.next() {
        if row.is_empty() {
            continue;
        }
        let row = String::from_utf8_lossy(row);
        let mut columns = row.split('\t');
        let plus = numstat_count(columns.next())?;
        let minus = numstat_count(columns.next())?;
        added = added.saturating_add(plus);
        removed = removed.saturating_add(minus);
        if columns.next() == Some("") && (parts.next().is_none() || parts.next().is_none()) {
            return Err("Git returned incomplete rename data.".into());
        }
    }
    Ok((added, removed))
}

fn numstat_count(value: Option<&str>) -> Result<u64, String> {
    match value {
        Some("-") => Ok(0),
        Some(value) => value
            .parse()
            .map_err(|_| "Git returned an invalid line count.".to_string()),
        None => Err("Git returned incomplete line counts.".into()),
    }
}

struct UntrackedStats {
    files: Vec<String>,
    lines_added: u64,
    more: bool,
}

fn untracked_stats(folder: &Path) -> Result<UntrackedStats, String> {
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
    let mut more = false;
    for (index, raw) in untracked
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .enumerate()
    {
        if index == 500 {
            more = true;
            break;
        }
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
        let Some(bytes) = read_untracked(&file)? else {
            more = true;
            changed.push(relative);
            continue;
        };
        let binary = bytes.contains(&0);
        let lines = if binary {
            0
        } else {
            String::from_utf8_lossy(&bytes).lines().count() as u64
        };
        added += lines;
        changed.push(relative);
    }
    Ok(UntrackedStats {
        files: changed,
        lines_added: added,
        more,
    })
}

fn read_untracked(path: &Path) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000);
    }
    let file = options
        .open(path)
        .map_err(|error| format!("Could not open an untracked file: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("Could not inspect an untracked file: {error}"))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > 2 * 1024 * 1024
    {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read an untracked file: {error}"))?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Ok(None);
    }
    Ok(Some(bytes))
}

/// Marks a chosen result without merging or changing any worktree.
pub fn keep_one(record: &mut RaceRecord, index: usize) -> Result<(), String> {
    let Some(_) = record.entries.get(index) else {
        return Err("That result is not in this race.".into());
    };
    for (at, other) in record.entries.iter_mut().enumerate() {
        if at != index {
            other.kept = false;
        }
    }
    let entry = &mut record.entries[index];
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
mod tests;
