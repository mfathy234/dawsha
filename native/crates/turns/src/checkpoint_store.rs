//! Takes, lists and restores a session's checkpoints in its git repository, through private refs and throwaway indexes.

use crate::checkpoints::{
    checkpoint_key, checkpoint_prefix, checkpoint_ref, next_undo_number, refs_to_prune,
    undo_prefix, undo_ref, valid_checkpoint_ref, valid_undo_ref, MAX_SESSION_CHECKPOINTS,
    MAX_SESSION_UNDOS,
};
use crate::git::{git, git_with_env, repo_root, QUICK};
use crate::paths::normalize_restore_paths;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PENDING_TTL_MS: u64 = 120_000;
const SAMPLE_KEY: &str = "0000000000000000";
const RUN_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_LISTED: usize = 1000;
const IDENTITY: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", "Dawsha"),
    ("GIT_AUTHOR_EMAIL", "dawsha@localhost"),
    ("GIT_COMMITTER_NAME", "Dawsha"),
    ("GIT_COMMITTER_EMAIL", "dawsha@localhost"),
];
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct Pending {
    root: PathBuf,
    commit: String,
    taken_at: u64,
}

/// The snapshots taken before each user message of the running app, held until the log shows that message.
#[derive(Default)]
pub struct CheckpointStore {
    pending: HashMap<String, Pending>,
}

/// What a restore did: the "before undo" snapshot it took (none when restoring from an undo snapshot), and the paths it could not remove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreOutcome {
    pub before_undo: Option<String>,
    pub skipped: Vec<String>,
}

fn now_millis() -> u64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

/// Runs git with the Dawsha identity and, when given, a throwaway index; a failed call returns git's own message.
pub(crate) fn run(
    root: &Path,
    args: &[&str],
    index: Option<&Path>,
    literal: bool,
) -> Result<String, String> {
    let index_text = index.map(|path| path.to_string_lossy().into_owned());
    let mut env: Vec<(&str, &str)> = IDENTITY.to_vec();
    if let Some(text) = index_text.as_deref() {
        env.push(("GIT_INDEX_FILE", text));
    }
    let outcome = git_with_env(root, args, RUN_TIMEOUT, literal, &env);
    if outcome.ok {
        Ok(outcome.stdout)
    } else {
        Err(outcome.message)
    }
}

struct TempFolder(PathBuf);

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs `work` with a path to a fresh index file that is removed afterwards; the real index is never touched.
pub(crate) fn with_temp_index<T>(
    work: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let dir = std::env::temp_dir().join(format!(
        "dawsha-checkpoint-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir)
        .map_err(|error| format!("Could not create a temporary folder: {error}"))?;
    let _guard = TempFolder(dir.clone());
    work(&dir.join("index"))
}

/// Commits the whole working tree (tracked and untracked, not ignored) through a throwaway index; HEAD and the real index stay untouched.
fn snapshot(root: &Path, message: &str) -> Result<String, String> {
    with_temp_index(|index| {
        let head = git(root, &["rev-parse", "--verify", "-q", "HEAD"], QUICK, true);
        let base: [&str; 2] = if head.ok {
            ["read-tree", "HEAD"]
        } else {
            ["read-tree", "--empty"]
        };
        run(root, &base, Some(index), true)?;
        run(root, &["add", "-A"], Some(index), true)?;
        let tree = run(root, &["write-tree"], Some(index), true)?;
        let parent = head.stdout.trim().to_string();
        let mut args = vec!["commit-tree", tree.trim(), "-m", message];
        if head.ok {
            args.extend(["-p", parent.as_str()]);
        }
        Ok(run(root, &args, None, true)?.trim().to_string())
    })
}

fn refs_under(root: &Path, prefix: &str) -> Vec<String> {
    let result = git(
        root,
        &[
            "for-each-ref",
            "--sort=creatordate",
            "--format=%(refname)",
            prefix,
        ],
        RUN_TIMEOUT,
        true,
    );
    if !result.ok {
        return Vec::new();
    }
    result
        .stdout
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn prune(root: &Path, prefix: &str, keep: usize) {
    let refs = refs_under(root, prefix);
    for old in refs_to_prune(&refs, keep) {
        git(root, &["update-ref", "-d", old.as_str()], QUICK, true);
    }
}

impl CheckpointStore {
    /// Takes the snapshot before a chat message is typed and holds it for the session. False when the folder is not a repository.
    pub fn prepare_checkpoint(&mut self, folder: &str, session_id: &str) -> Result<bool, String> {
        if checkpoint_ref(session_id, SAMPLE_KEY).is_none() {
            return Ok(false);
        }
        let Some(root) = repo_root(folder) else {
            return Ok(false);
        };
        let commit = snapshot(&root, "Dawsha checkpoint")
            .map_err(|error| format!("Could not prepare Dawsha checkpoint: {error}"))?;
        let pending = Pending {
            root,
            commit,
            taken_at: now_millis(),
        };
        self.pending.insert(session_id.to_string(), pending);
        Ok(true)
    }

    /// Files the session's held snapshot under the user message it preceded. None when there is none, it is stale, or it was taken before `seen_after` (the previous user message was seen).
    pub fn store_checkpoint(
        &mut self,
        folder: &str,
        session_id: &str,
        message_id: &str,
        seen_after: u64,
    ) -> Result<Option<String>, String> {
        let Some(reference) = checkpoint_ref(session_id, &checkpoint_key(message_id)) else {
            return Ok(None);
        };
        let Some(held) = self.pending.remove(session_id) else {
            return Ok(None);
        };
        let stale = now_millis().saturating_sub(held.taken_at) > PENDING_TTL_MS;
        if stale || held.taken_at < seen_after {
            return Ok(None);
        }
        let Some(root) = repo_root(folder) else {
            return Ok(None);
        };
        if root != held.root {
            return Ok(None);
        }
        run(
            &root,
            &["update-ref", reference.as_str(), held.commit.as_str()],
            None,
            true,
        )
        .map_err(|error| format!("Could not store Dawsha checkpoint: {error}"))?;
        prune(
            &root,
            &checkpoint_prefix(session_id),
            MAX_SESSION_CHECKPOINTS,
        );
        Ok(Some(reference))
    }
}

/// The checkpoint ref of each given user message that has one.
pub fn list_checkpoints(
    folder: &str,
    session_id: &str,
    message_ids: &[String],
) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    if checkpoint_ref(session_id, SAMPLE_KEY).is_none() {
        return found;
    }
    let Some(root) = repo_root(folder) else {
        return found;
    };
    let refs: HashSet<String> = refs_under(&root, &checkpoint_prefix(session_id))
        .into_iter()
        .collect();
    for id in message_ids.iter().take(MAX_LISTED) {
        let reference = checkpoint_ref(session_id, &checkpoint_key(id))
            .filter(|reference| refs.contains(reference));
        if let Some(reference) = reference {
            found.insert(id.clone(), reference);
        }
    }
    found
}

fn save_undo_snapshot(root: &Path, session_id: &str) -> Result<String, String> {
    let existing = refs_under(root, &undo_prefix(session_id));
    let reference =
        undo_ref(session_id, next_undo_number(&existing, session_id)).ok_or("Invalid session.")?;
    let commit = snapshot(root, "Dawsha undo snapshot")?;
    run(
        root,
        &["update-ref", reference.as_str(), commit.as_str()],
        None,
        true,
    )?;
    prune(root, &undo_prefix(session_id), MAX_SESSION_UNDOS);
    Ok(reference)
}

/// False when the file's folder resolves (through links) to somewhere outside the repository.
pub(crate) fn under_root(root: &Path, path: &str) -> bool {
    let Ok(real_root) = fs::canonicalize(root) else {
        return false;
    };
    let Some(parent) = root.join(path).parent().map(Path::to_path_buf) else {
        return false;
    };
    fs::canonicalize(parent).is_ok_and(|real| real.starts_with(&real_root))
}

pub(crate) fn is_ignored(root: &Path, path: &str) -> bool {
    git(
        root,
        &["check-ignore", "-q", "--", path],
        RUN_TIMEOUT,
        false,
    )
    .ok
}

/// Deletes a file the reply created. Returns false, leaving it alone, for a folder, a file outside the repository, or an ignored file: the snapshot never held those, so their absence proves nothing.
fn remove_created(root: &Path, path: &str) -> Result<bool, String> {
    let full = root.join(path);
    let Ok(info) = fs::symlink_metadata(&full) else {
        return Ok(true);
    };
    if info.is_dir() || !under_root(root, path) || is_ignored(root, path) {
        return Ok(false);
    }
    fs::remove_file(&full).map_err(|error| format!("Could not delete {path}: {error}"))?;
    Ok(true)
}

/// Writes the paths the checkpoint holds back from it and deletes the ones it lacks; returns the paths that were skipped.
fn apply_restore(root: &Path, reference: &str, wanted: &[String]) -> Result<Vec<String>, String> {
    let mut args = vec!["ls-tree", "-r", "-z", "--name-only", reference, "--"];
    args.extend(wanted.iter().map(String::as_str));
    let listed = run(root, &args, None, true)?;
    let in_tree: HashSet<&str> = listed.split('\0').filter(|part| !part.is_empty()).collect();
    let present: Vec<&str> = wanted
        .iter()
        .map(String::as_str)
        .filter(|path| in_tree.contains(path))
        .collect();
    if !present.is_empty() {
        with_temp_index(|index| {
            run(root, &["read-tree", reference], Some(index), true)?;
            let mut checkout = vec!["checkout-index", "--force", "--"];
            checkout.extend(present.iter().copied());
            run(root, &checkout, Some(index), true).map(|_| ())
        })?;
    }
    let mut skipped = Vec::new();
    for path in wanted
        .iter()
        .filter(|path| !in_tree.contains(path.as_str()))
    {
        if !remove_created(root, path)? {
            skipped.push(path.clone());
        }
    }
    Ok(skipped)
}

/// Puts back only `paths`, the files one reply changed. Restoring from an undo snapshot (redo) takes no new undo snapshot.
pub fn restore_checkpoint(
    folder: &str,
    session_id: &str,
    reference: &str,
    paths: &[String],
) -> Result<RestoreOutcome, String> {
    let is_undo = valid_undo_ref(session_id, reference);
    if !is_undo && !valid_checkpoint_ref(session_id, reference) {
        return Err("Invalid checkpoint.".to_string());
    }
    let root =
        repo_root(folder).ok_or_else(|| "This folder is not a git repository.".to_string())?;
    let wanted = normalize_restore_paths(&root, paths)?;
    if !git(
        &root,
        &["show-ref", "--verify", "--quiet", reference],
        QUICK,
        true,
    )
    .ok
    {
        return Err("Checkpoint no longer exists.".to_string());
    }
    let outcome = if is_undo {
        apply_restore(&root, reference, &wanted).map(|skipped| RestoreOutcome {
            before_undo: None,
            skipped,
        })
    } else {
        save_undo_snapshot(&root, session_id).and_then(|before_undo| {
            apply_restore(&root, reference, &wanted).map(|skipped| RestoreOutcome {
                before_undo: Some(before_undo),
                skipped,
            })
        })
    };
    outcome.map_err(|error| format!("Could not restore the files: {error}"))
}
