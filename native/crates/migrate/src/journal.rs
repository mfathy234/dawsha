//! The journal of the last import: enough to finish a stopped one, or to take it back.

use crate::counted;
use crate::files::{self, sha};
use crate::plan::missions;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const APPLYING: &str = "applying";
pub(crate) const DONE: &str = "done";
const UNDOING: &str = "undoing";

pub(crate) struct Step {
    pub rel: String,
    /// The checksum of the native file before, `None` when there was none.
    pub before: Option<String>,
    pub after: String,
}

pub(crate) struct Journal {
    pub state: String,
    pub stamp: String,
    pub steps: Vec<Step>,
    /// Added missions as (id, checksum of the body).
    pub missions: Vec<(String, String)>,
}

pub(crate) fn path(native: &Path) -> PathBuf {
    native.join("import").join("journal.json")
}

pub(crate) fn backup_folder(native: &Path, stamp: &str) -> PathBuf {
    native.join("backups").join(stamp)
}

pub(crate) fn staged_out(native: &Path, at: usize) -> PathBuf {
    crate::stage::staging(native)
        .join("out")
        .join(at.to_string())
}

pub(crate) fn staged_missions(native: &Path) -> PathBuf {
    crate::stage::staging(native)
        .join("out")
        .join("missions.json")
}

pub(crate) fn save(native: &Path, journal: &Journal) -> Result<(), String> {
    let value = json!({
        "version": 1,
        "state": journal.state,
        "stamp": journal.stamp,
        "steps": journal.steps.iter().map(|s| json!({"file": s.rel, "before": s.before, "after": s.after})).collect::<Vec<_>>(),
        "missions": journal.missions,
    });
    files::write(&path(native), value.to_string().as_bytes())
}

pub(crate) fn load(native: &Path) -> Result<Option<Journal>, String> {
    let damaged =
        || "The import journal is damaged. The copies are in the backups folder.".to_string();
    let Some(bytes) = files::read(&path(native), files::JSON_MAX)? else {
        return Ok(None);
    };
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| damaged())?;
    let text = |v: &Value| v.as_str().map(str::to_string);
    let stamp = text(&value["stamp"]).ok_or_else(damaged)?;
    files::plain(&stamp)?;
    let mut steps = Vec::new();
    for step in value["steps"].as_array().ok_or_else(damaged)? {
        let rel = text(&step["file"]).ok_or_else(damaged)?;
        files::plain(&rel)?;
        steps.push(Step {
            rel,
            before: text(&step["before"]),
            after: text(&step["after"]).ok_or_else(damaged)?,
        });
    }
    Ok(Some(Journal {
        state: text(&value["state"]).ok_or_else(damaged)?,
        stamp,
        steps,
        missions: value["missions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| Some((text(&m[0])?, text(&m[1])?)))
            .collect(),
    }))
}

pub(crate) fn clear_staging(native: &Path) {
    let _ = fs::remove_dir_all(crate::stage::staging(native));
}

/// Puts every step in place. A step already in place is passed over, so this can be run again.
pub(crate) fn run(native: &Path, journal: &Journal, limit: usize) -> Result<Vec<String>, String> {
    let mut changed = Vec::new();
    for (at, step) in journal.steps.iter().enumerate() {
        if at >= limit {
            return Ok(changed);
        }
        let target = native.join(&step.rel);
        let now = files::sha_of(&target)?;
        if now.as_ref() == Some(&step.after) {
            continue;
        }
        if now != step.before {
            changed.push(format!(
                "{} changed since the import stopped, so it was left as it is.",
                step.rel
            ));
            continue;
        }
        let bytes = fs::read(staged_out(native, at))
            .ok()
            .filter(|bytes| sha(bytes) == step.after)
            .ok_or_else(|| format!("The copy of {} is missing or damaged.", step.rel))?;
        files::write(&target, &bytes)?;
    }
    if limit > journal.steps.len() && !journal.missions.is_empty() {
        let bytes = fs::read(staged_missions(native))
            .map_err(|_| "The copy of the missions is missing.")?;
        let rows: Vec<missions::Row> = serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|v| {
                v.as_array()
                    .map(|l| l.iter().filter_map(missions::Row::from_json).collect())
            })
            .ok_or("The copy of the missions is damaged.")?;
        missions::insert(native, &rows)?;
    }
    Ok(changed)
}

/// What a stopped import did at the next start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resumed {
    Finished(Vec<String>),
    TakenBack(String),
}

/// Finishes an import that was stopped, or takes it back when it cannot be finished.
pub fn resume(native: &Path) -> Result<Option<Resumed>, String> {
    let Some(mut journal) = load(native)? else {
        return Ok(None);
    };
    if journal.state == UNDOING {
        undo(native)?;
        return Ok(Some(Resumed::TakenBack("The undo was finished.".into())));
    }
    if journal.state != APPLYING {
        return Ok(None);
    }
    match run(native, &journal, usize::MAX) {
        Ok(changed) => {
            journal.state = DONE.into();
            save(native, &journal)?;
            clear_staging(native);
            Ok(Some(Resumed::Finished(changed)))
        }
        Err(why) => {
            undo(native)?;
            Ok(Some(Resumed::TakenBack(format!(
                "{why} The stopped import was taken back."
            ))))
        }
    }
}

/// The files an undo would put back, or `None` when there is no import to take back.
pub fn undo_list(native: &Path) -> Option<Vec<String>> {
    let journal = load(native).ok().flatten()?;
    let mut list: Vec<String> = Vec::new();
    let mut histories = 0;
    for step in &journal.steps {
        if step.rel.starts_with("local-history/") {
            histories += 1;
            continue;
        }
        let edited =
            files::sha_of(&native.join(&step.rel)).ok().flatten() != Some(step.after.clone());
        list.push(if edited {
            format!(
                "{} (changed since the import; today's copy is kept)",
                step.rel
            )
        } else {
            step.rel.clone()
        });
    }
    if histories > 0 {
        list.push(counted(histories, "file history"));
    }
    if !journal.missions.is_empty() {
        list.push(counted(journal.missions.len(), "added mission"));
    }
    Some(list)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    /// Where the files that had changed since the import were copied.
    pub kept: Option<PathBuf>,
    pub notes: Vec<String>,
}

/// Whether every file an undo has to put back has a whole backup. Asked before anything is changed.
fn check_backups(native: &Path, backup: &Path, journal: &Journal) -> Result<(), String> {
    for step in &journal.steps {
        let Some(before) = &step.before else { continue };
        if files::sha_of(&native.join(&step.rel))?.as_ref() == Some(before) {
            continue;
        }
        if files::sha_of(&backup.join(&step.rel))?.as_ref() != Some(before) {
            return Err(format!(
                "The backup of {} is missing or damaged, so nothing was changed.",
                step.rel
            ));
        }
    }
    Ok(())
}

/// Puts the native files back as they were before the last import. A file that changed since is copied
/// to `after-import` first, so nothing is lost.
pub fn undo(native: &Path) -> Result<Undone, String> {
    let mut journal = load(native)?.ok_or("There is no import to undo.")?;
    let backup = backup_folder(native, &journal.stamp);
    if let Err(why) = check_backups(native, &backup, &journal) {
        // Nothing can finish this undo, so it must not be tried at every start or hold up a new import.
        if journal.state != DONE {
            journal.state = DONE.into();
            save(native, &journal)?;
        }
        return Err(why);
    }
    journal.state = UNDOING.into();
    save(native, &journal)?;
    let later = backup.join("after-import");
    let mut kept = None;
    for step in journal.steps.iter().rev() {
        let target = native.join(&step.rel);
        let now = files::sha_of(&target)?;
        if now == step.before {
            continue;
        }
        if let Some(now) = now.filter(|now| *now != step.after) {
            let copy = later.join(&step.rel);
            if !copy.exists() {
                let bytes =
                    fs::read(&target).map_err(|_| format!("{} could not be read.", step.rel))?;
                debug_assert_eq!(sha(&bytes), now);
                files::write(&copy, &bytes)?;
            }
            kept = Some(later.clone());
        }
        match &step.before {
            Some(before) => {
                let bytes = fs::read(backup.join(&step.rel))
                    .ok()
                    .filter(|bytes| sha(bytes) == *before)
                    .ok_or_else(|| format!("The backup of {} is missing or damaged.", step.rel))?;
                files::write(&target, &bytes)?;
            }
            None => match fs::remove_file(&target) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(format!("{} could not be removed.", step.rel)),
            },
        }
    }
    let stayed = missions::remove(native, &journal.missions)?;
    fs::remove_file(path(native)).map_err(|_| "The import journal could not be removed.")?;
    clear_staging(native);
    let notes = if stayed > 0 {
        vec![format!(
            "{} changed since the import, so it stays.",
            counted(stayed, "mission")
        )]
    } else {
        Vec::new()
    };
    Ok(Undone { kept, notes })
}
