//! Deleting one item. The slow walk comes first; the item is listed again and every lock checked right before it is
//! removed, and nothing is ever forced.

use super::builds::inside_project;
use super::{any_inside, list_leftovers, measure, InUse, LeftKind, Leftover};
use crate::repo_lock::{try_lock_repo, REPO_BUSY};
use crate::worktree_folder::remove_worktree_folder;
use crate::worktree_git::{git, GIT_TIMEOUT};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

const CHANGED: &str = "It changed since the list was made.";
const LOG_DAYS: u64 = 30;

/// The item as it is now, when nothing about it changed for the worse.
fn still_free(item: &Leftover, in_use: &InUse) -> Result<Leftover, String> {
    let projects = [item.project.clone()];
    let now = list_leftovers(&projects, in_use, false, Some(item.kind))
        .items
        .into_iter()
        .find(|found| found.id == item.id)
        .ok_or(CHANGED)?;
    if let Some(reason) = &now.lock {
        return Err(format!("{reason}."));
    }
    if now.sha != item.sha || (item.safe && !now.safe) {
        return Err(CHANGED.into());
    }
    Ok(now)
}

fn read(live: &Mutex<InUse>) -> InUse {
    live.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The last look at what is working, taken after the checks that need git.
fn not_taken(root: &str, live: &Mutex<InUse>) -> Result<(), String> {
    let used = read(live);
    if any_inside(root, &used.sessions) || any_inside(root, &used.runs) {
        return Err("Something started working in it.".into());
    }
    Ok(())
}

fn nothing_nested(item: &Leftover) -> Result<(), String> {
    let folder = Path::new(&item.path);
    if !folder.exists() {
        return Ok(());
    }
    let own = item.kind == LeftKind::Worktree;
    match measure(folder, own, &|| false).and_then(|found| found.lock()) {
        Some(reason) => Err(format!("{reason}.")),
        None => Ok(()),
    }
}

fn build_folder(item: &Leftover) -> Result<(), String> {
    let folder = inside_project(Path::new(&item.project), Path::new(&item.path)).ok_or(CHANGED)?;
    // The standard library removes links and junctions themselves and never enters them.
    match fs::remove_dir_all(&folder) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "A file in it is in use, so some of it is still there ({error})."
        )),
    }
}

fn worktree(item: &Leftover, live: &Mutex<InUse>) -> Result<(), String> {
    nothing_nested(item)?;
    let _lock = try_lock_repo(&item.repo).ok_or(REPO_BUSY)?;
    let now = still_free(item, &read(live))?;
    not_taken(&now.path, live)?;
    match remove_worktree_folder(Path::new(&now.repo), Path::new(&now.path), false) {
        Some(problem) => Err(problem),
        None => Ok(()),
    }
}

/// Adds the branch to the log, dropping lines older than 30 days.
fn remember(log: &Path, item: &Leftover) -> io::Result<()> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |span| span.as_secs());
    let oldest = now.saturating_sub(LOG_DAYS * 86_400);
    let held = match fs::read_to_string(log) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let mut text: String = held
        .lines()
        .filter(|line| {
            let at = line
                .split('\t')
                .next()
                .and_then(|at| at.parse::<u64>().ok());
            at.is_some_and(|at| at >= oldest)
        })
        .map(|line| format!("{line}\n"))
        .collect();
    text.push_str(&format!(
        "{now}\t{}\t{}\t{}\n",
        item.repo, item.branch, item.sha
    ));
    if let Some(folder) = log.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(log, text)
}

fn branch(item: &Leftover, log: &Path) -> Result<(), String> {
    let _lock = try_lock_repo(&item.repo).ok_or(REPO_BUSY)?;
    remember(log, item).map_err(|_| "Could not write the log, so it was kept.")?;
    let run = git(
        Path::new(&item.repo),
        &["branch", "-d", "--", &item.branch],
        GIT_TIMEOUT,
    );
    if run.ok {
        Ok(())
    } else {
        Err(run.error_or("git kept it."))
    }
}

/// Deletes one listed item, or says why it was skipped. `live` is what is working now, kept current by the caller and
/// read again right before the removal. `log` records deleted branches.
pub fn delete_leftover(item: &Leftover, live: &Mutex<InUse>, log: &Path) -> Result<(), String> {
    match item.kind {
        LeftKind::Worktree => worktree(item, live),
        LeftKind::Build => {
            nothing_nested(item)?;
            let now = still_free(item, &read(live))?;
            not_taken(&now.project, live)?;
            build_folder(&now)
        }
        LeftKind::Branch => branch(&still_free(item, &read(live))?, log),
    }
}
