//! The git work of a run, all of it off the window's thread: the collecting branch in a worktree of its own, one worktree
//! per task, what a task changed, its commit and the merge. The person's own checkout and branch are never touched and
//! nothing is pushed.

use crate::worktree_launch::short_id;
use crate::worktree_setup::store_at;
use dawsha_core::local_path::{is_local, stays_local};
use dawsha_git::{check_local, run_git, READ_ONLY_SAFE};
use dawsha_orchestrator::Agent;
use dawsha_workspace::{create_session_worktree, SessionStart};
use std::collections::BTreeMap;
use std::fs::File;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

const TIMEOUT: Duration = Duration::from_secs(120);
/// For the commands that run the repository's own hooks.
const HOOKED: Duration = Duration::from_secs(10 * 60);
const OUTPUT_TAIL: usize = 2_000;
const BATCH: usize = 100;
const NOT_LOCAL: &str = "Network and device paths are not opened.";
const NOT_REPO: &str =
    "This project is not a git repository with a commit, so tasks cannot get their own worktrees.";

/// One lock for each repository: two merges or worktree additions at once would trip over git's own lock files.
static REPOSITORIES: Mutex<BTreeMap<String, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());

fn repository(project: &str) -> Arc<Mutex<()>> {
    let mut all = held(&REPOSITORIES);
    Arc::clone(
        all.entry(dawsha_orchestrator::rules::key(project))
            .or_default(),
    )
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs a command whose hooks may take long. On a failure it gives what git and the hook said; past the limit the
/// whole process tree is stopped.
fn hooked(folder: &Path, args: &[&str]) -> Result<(), String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    check_local(folder)?;
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let said = std::env::temp_dir().join(format!("dawsha-git-{}-{number}.log", std::process::id()));
    let result = run_hooked(folder, args, &said);
    let _ = std::fs::remove_file(&said);
    result
}

fn run_hooked(folder: &Path, args: &[&str], said: &Path) -> Result<(), String> {
    let cannot = |_| "Could not start Git.".to_string();
    let out = File::create(said).map_err(cannot)?;
    let mut command = Command::new("git");
    command
        .args(["--literal-pathspecs", "-c", "core.quotepath=false"])
        .args(READ_ONLY_SAFE)
        .args(args)
        .current_dir(folder)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .stdin(Stdio::null())
        .stdout(out.try_clone().map_err(cannot)?)
        .stderr(out);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command.spawn().map_err(cannot)?;
    let started = Instant::now();
    let tail = || {
        let text = std::fs::read(said).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        let skip = text.chars().count().saturating_sub(OUTPUT_TAIL);
        text.chars()
            .skip(skip)
            .collect::<String>()
            .trim()
            .to_string()
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err(tail()),
            Ok(None) if started.elapsed() < HOOKED => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                dawsha_missions::provider::kill_tree(&mut child);
                return Err(format!(
                    "Git did not finish in time and was stopped. {}",
                    tail()
                ));
            }
        }
    }
}

fn usable(folder: &str) -> Result<&Path, String> {
    let path = Path::new(folder);
    if !is_local(path) || !stays_local(path) {
        return Err(NOT_LOCAL.into());
    }
    if !path.is_dir() {
        return Err(format!("The folder {folder} does not exist."));
    }
    Ok(path)
}

fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    run_git(folder, args, TIMEOUT)
        .map(|out| String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

fn names(folder: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    Ok(git(folder, args)?
        .split('\0')
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect())
}

fn commit_of(folder: &Path, name: &str) -> Option<String> {
    let spec = format!("{name}^{{commit}}");
    git(folder, &["rev-parse", "--verify", "-q", &spec]).ok()
}

fn merging(folder: &Path) -> bool {
    commit_of(folder, "MERGE_HEAD").is_some()
}

/// The words of a branch name from the goal: `dawsha/build-the-loyalty-card`.
pub fn branch_of(goal: &str) -> String {
    let words = goal
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(5)
        .collect::<Vec<_>>()
        .join("-");
    let words: String = words.chars().take(40).collect();
    let words = words.trim_end_matches('-');
    format!("dawsha/{}", if words.is_empty() { "work" } else { words })
}

/// Where a run starts: a new branch at the commit the person's checkout stands on, under a name nothing holds.
pub fn reserve(project: &str, wanted: &str) -> Result<(String, String), String> {
    let folder = usable(project)?;
    let lock = repository(project);
    let _lock = held(&lock);
    let base = commit_of(folder, "HEAD").ok_or(NOT_REPO)?;
    let name = (1..100)
        .map(|n| match n {
            1 => wanted.to_string(),
            n => format!("{wanted}-{n}"),
        })
        .find(|name| commit_of(folder, &format!("refs/heads/{name}")).is_none())
        .ok_or("There are too many branches with this name.")?;
    git(folder, &["branch", "--no-track", &name, &base])?;
    Ok((name, base))
}

/// The worktree the finished tasks are merged in, made when it is not there.
fn collecting(project: &Path, collect: &Path, branch: &str) -> Result<(), String> {
    if !is_local(collect) {
        return Err(NOT_LOCAL.into());
    }
    let text = collect.to_string_lossy().into_owned();
    if !collect.join(".git").exists() {
        if let Some(parent) = collect.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("Could not make the merge folder: {error}"))?;
        }
        git(project, &["worktree", "prune"])?;
        git(project, &["worktree", "add", &text, branch])?;
    }
    let head = git(collect, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    if head != branch {
        return Err(format!("The merge folder is not on {branch}."));
    }
    Ok(())
}

/// Where a task of a run works.
#[derive(Debug, Clone)]
pub struct TaskPlace {
    pub project: String,
    pub collect: PathBuf,
    pub run_branch: String,
    pub task: String,
    /// The worktree and branch of an earlier try.
    pub held: Option<(String, String)>,
}

/// The task's worktree and branch: the ones it has, or new ones from the collecting branch's tip.
pub fn task_worktree(place: &TaskPlace) -> Result<(String, String), String> {
    let project = usable(&place.project)?;
    let lock = repository(&place.project);
    let _lock = held(&lock);
    collecting(project, &place.collect, &place.run_branch)?;
    if let Some((worktree, branch)) = &place.held {
        let path = Path::new(worktree);
        if is_local(path) && stays_local(path) && path.join(".git").exists() {
            return Ok((worktree.clone(), branch.clone()));
        }
    }
    let commit = commit_of(project, &format!("refs/heads/{}", place.run_branch))
        .ok_or("The collecting branch is gone.")?;
    let start = SessionStart {
        commit,
        branch_label: format!("task-{}", place.task),
    };
    // A registry of its own: no setup command is run for these worktrees, so none is left waiting.
    let mut store = store_at(place.collect.with_extension("pending.json"));
    let made = create_session_worktree(
        &mut store,
        &place.project,
        &short_id(SystemTime::now()),
        Some(&start),
        Instant::now(),
    )?;
    store.pending.complete(&made.path);
    Ok((made.path, made.branch))
}

/// The files a task's worktree changed against what it started from, committed or not.
pub fn changed(worktree: &str, branch: &str, run_branch: &str) -> Result<Vec<String>, String> {
    let folder = usable(worktree)?;
    let head = git(folder, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    if head != branch {
        return Err(format!("The worktree left its branch {branch}."));
    }
    // While the collecting branch is being merged in, only what differs from it is this task's own.
    let base = if merging(folder) {
        "MERGE_HEAD".to_string()
    } else {
        git(folder, &["merge-base", "HEAD", run_branch])?
    };
    let mut files = names(
        folder,
        &["diff", "--name-only", "--no-renames", "-z", &base],
    )?;
    files.extend(names(
        folder,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?);
    files.sort();
    files.dedup();
    Ok(files)
}

fn marked(file: &Path) -> bool {
    std::fs::read(file).is_ok_and(|bytes| {
        bytes
            .split(|byte| *byte == b'\n')
            .any(|line| line.starts_with(b"<<<<<<< ") || line.starts_with(b">>>>>>> "))
    })
}

/// The folder of the project inside its repository: empty at the top, else ending with a slash.
pub fn prefix(project: &str) -> Result<String, String> {
    git(usable(project)?, &["rev-parse", "--show-prefix"])
}

/// Commits what is not committed yet of the files the task changed. The repository's own hooks run.
pub fn commit(
    project: &str,
    worktree: &str,
    files: &[String],
    message: &str,
) -> Result<(), String> {
    let folder = usable(worktree)?;
    let lock = repository(project);
    let _lock = held(&lock);
    let dirty = names(
        folder,
        &["diff", "--name-only", "--no-renames", "-z", "HEAD"],
    )?;
    let new = names(
        folder,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?;
    let unmerged = names(folder, &["diff", "--name-only", "--diff-filter=U", "-z"])?;
    let own: Vec<&str> = files
        .iter()
        .filter(|file| dirty.contains(file) || new.contains(file) || unmerged.contains(file))
        .map(String::as_str)
        .collect();
    if merging(folder) {
        if let Some(file) = own.iter().find(|file| marked(&folder.join(file))) {
            return Err(format!("{file} still has conflict markers. Resolve them."));
        }
    }
    for batch in own.chunks(BATCH) {
        let args: Vec<&str> = ["add", "-A", "--"]
            .into_iter()
            .chain(batch.iter().copied())
            .collect();
        git(folder, &args)?;
    }
    let staged = run_git(folder, &["diff", "--cached", "--quiet"], TIMEOUT).is_err();
    if staged || merging(folder) {
        hooked(folder, &["commit", "-q", "-m", message])?;
    }
    Ok(())
}

/// How a merge into the collecting branch went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merged {
    Yes,
    /// The files that conflict; the collecting branch was put into the task's worktree for its agent to resolve.
    Conflict(Vec<String>),
}

pub fn merge(place: &TaskPlace, message: &str) -> Result<Merged, String> {
    let project = usable(&place.project)?;
    let (worktree, branch) = place.held.as_ref().ok_or("The task has no worktree.")?;
    let lock = repository(&place.project);
    let _lock = held(&lock);
    collecting(project, &place.collect, &place.run_branch)?;
    let collect = place.collect.as_path();
    if merging(collect) {
        git(collect, &["merge", "--abort"])?;
    }
    let Err(error) = hooked(
        collect,
        &["merge", "--no-ff", "--no-edit", "-m", message, branch],
    ) else {
        return Ok(Merged::Yes);
    };
    let conflicts = names(collect, &["diff", "--name-only", "--diff-filter=U", "-z"])?;
    if merging(collect) {
        git(collect, &["merge", "--abort"])?;
    }
    if conflicts.is_empty() {
        return Err(error);
    }
    let own = usable(worktree)?;
    // It stops at the conflicts, which is the point.
    let _ = hooked(own, &["merge", "--no-ff", "--no-commit", &place.run_branch]);
    Ok(Merged::Conflict(conflicts))
}

/// One clean-up as it was committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeedMade {
    pub commit: String,
    pub files: Vec<String>,
    pub added: u32,
    pub removed: u32,
}

/// The files a worktree changed since its last commit, new ones included.
pub fn uncommitted(worktree: &str) -> Result<Vec<String>, String> {
    let folder = usable(worktree)?;
    let mut files = names(
        folder,
        &["diff", "--name-only", "--no-renames", "-z", "HEAD"],
    )?;
    files.extend(names(
        folder,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?);
    files.sort();
    files.dedup();
    Ok(files)
}

/// Puts files back as the worktree's last commit has them; the ones it does not have are taken away.
/// A file reached through a linked folder is somewhere else, so it is never touched.
pub fn put_back(worktree: &str, files: &[String]) -> Result<(), String> {
    let folder = usable(worktree)?;
    let root = std::fs::canonicalize(folder)
        .map_err(|error| format!("Could not open the worktree: {error}"))?;
    let inside = |path: &Path| {
        let parent = path.parent().and_then(|p| std::fs::canonicalize(p).ok());
        parent.is_some_and(|parent| parent.starts_with(&root))
    };
    for batch in files.chunks(BATCH) {
        let listed: Vec<&str> = ["ls-tree", "-r", "--name-only", "-z", "HEAD", "--"]
            .into_iter()
            .chain(batch.iter().map(String::as_str))
            .collect();
        let known = names(folder, &listed)?;
        if !known.is_empty() {
            let args: Vec<&str> = ["checkout", "-q", "HEAD", "--"]
                .into_iter()
                .chain(known.iter().map(String::as_str))
                .collect();
            git(folder, &args)?;
        }
        for new in batch.iter().filter(|file| !known.contains(file)) {
            let path = folder.join(new);
            let plain = Path::new(new)
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)));
            if !plain || !is_local(&path) || !stays_local(&path) {
                continue;
            }
            if !inside(&path) {
                return Err(format!("{new} is reached through a linked folder."));
            }
            if path.is_file() {
                std::fs::remove_file(&path)
                    .map_err(|error| format!("Could not put {new} back: {error}"))?;
            }
        }
    }
    Ok(())
}

/// What the worktree's last commit changed: its name, its files and the lines it added and removed.
pub fn last_commit(worktree: &str) -> Result<WeedMade, String> {
    let folder = usable(worktree)?;
    let commit = commit_of(folder, "HEAD").ok_or("The clean-up could not be committed.")?;
    let said = git(
        folder,
        &["show", "--numstat", "--no-renames", "--format=", "HEAD"],
    )?;
    let mut made = WeedMade {
        commit,
        files: Vec::new(),
        added: 0,
        removed: 0,
    };
    for line in said.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(added), Some(removed), Some(file)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        // A file that is not text has no line counts.
        made.added += added.parse::<u32>().unwrap_or(0);
        made.removed += removed.parse::<u32>().unwrap_or(0);
        made.files.push(file.to_string());
    }
    Ok(made)
}

/// Takes one clean-up into the collecting branch, through its own worktree. One that no longer fits leaves the branch
/// exactly as it was.
pub fn keep_weed(
    project: &str,
    collect: &Path,
    run_branch: &str,
    commit: &str,
) -> Result<(), String> {
    const NO_FIT: &str =
        "This clean-up no longer fits the work, so it was left out. The work is as it was.";
    let folder = usable(project)?;
    if !dawsha_orchestrator::steps::is_commit(commit) {
        return Err("That clean-up has no commit.".into());
    }
    let lock = repository(project);
    let _lock = held(&lock);
    collecting(folder, collect, run_branch)?;
    if merging(collect) {
        git(collect, &["merge", "--abort"])?;
    }
    commit_of(collect, commit).ok_or("That clean-up's commit is gone.")?;
    if hooked(collect, &["cherry-pick", commit]).is_ok() {
        return Ok(());
    }
    if commit_of(collect, "CHERRY_PICK_HEAD").is_some() {
        git(collect, &["cherry-pick", "--abort"])?;
    }
    Err(NO_FIT.into())
}

/// Takes the merge folder of a run off the disk; the branch stays.
pub fn remove_collecting(project: &str, collect: &Path) -> Result<(), String> {
    let folder = usable(project)?;
    let lock = repository(project);
    let _lock = held(&lock);
    if collect.join(".git").exists() {
        git(folder, &["worktree", "remove", &collect.to_string_lossy()])?;
    }
    Ok(())
}

/// The start arguments that pick the agent's model, with the model loaded first when it runs on this PC.
/// Slow for a local model, so never on the window's thread.
pub fn model_args(agent: &Agent, more: &crate::settings_more::More) -> Result<Vec<String>, String> {
    use dawsha_models::{start_args, Maker, Model};
    let maker = match agent.kind.as_str() {
        "claude" => Maker::Claude,
        "codex" => Maker::Codex,
        "agy" => Maker::Antigravity,
        "local" => Maker::Local,
        _ => return Err("Dawsha cannot start that agent.".into()),
    };
    let Some(id) = agent.model.as_deref().filter(|id| !id.is_empty()) else {
        if maker == Maker::Local {
            return Err(crate::system_words::on(
                "Choose which model on this PC to use.",
                "Choose which model on this Mac to use.",
            )
            .into());
        }
        return Ok(Vec::new());
    };
    // Claude and Codex take a name as it is; the others need what the catalog knows about the model.
    if matches!(maker, Maker::Claude | Maker::Codex) {
        let model = Model {
            id: id.to_string(),
            ..crate::model_list::as_set(maker)
        };
        return Ok(start_args(&model, None, None));
    }
    let catalog = crate::model_list::read_catalog(&crate::model_search::addresses(more));
    let mut model = catalog
        .models
        .into_iter()
        .find(|model| model.maker == maker && model.id == id)
        .ok_or_else(|| format!("The model {id} is not available now."))?;
    if maker == Maker::Local {
        let window = crate::model_list::prepare_local(&model)?;
        model.local = model.local.map(|local| dawsha_models::Local {
            loaded: Some(window),
            ..local
        });
    }
    Ok(start_args(&model, None, None))
}
