//! Puts the merged files in place: staged copies first, then backups, then the journal, then the renames.

use crate::files::{self, sha};
use crate::journal::{self, Journal, Step, APPLYING, DONE};
use crate::plan::{self, SettingsCodec};
use crate::Staged;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub lines: Vec<String>,
    pub notes: Vec<String>,
    /// Where the files that changed were copied; `None` when nothing had to change.
    pub backup: Option<PathBuf>,
}

/// Merges the staged copies into the native folder. Nothing is left half done: a failed write takes
/// the earlier ones back. `stamp` names the backup folder.
pub fn apply(
    native: &Path,
    staged: &Staged,
    codec: &dyn SettingsCodec,
    stamp: &str,
) -> Result<Outcome, String> {
    apply_stopping_after(native, staged, codec, stamp, usize::MAX)
}

/// [`apply`], stopping dead after `limit` files as a killed process would.
pub fn apply_stopping_after(
    native: &Path,
    staged: &Staged,
    codec: &dyn SettingsCodec,
    stamp: &str,
    limit: usize,
) -> Result<Outcome, String> {
    if let Some(stopped) = journal::load(native)? {
        if stopped.state != DONE {
            return Err(
                "An earlier import stopped. Start Dawsha Native again to finish it.".into(),
            );
        }
    }
    let planned = plan::build(native, staged, codec)?;
    let mut outcome = Outcome {
        lines: planned.lines,
        notes: planned.notes,
        backup: None,
    };
    if planned.files.is_empty() && planned.missions.is_empty() {
        journal::clear_staging(native);
        return Ok(outcome);
    }
    let mut stamp = stamp.to_string();
    files::plain(&stamp)?;
    while journal::backup_folder(native, &stamp).exists() {
        stamp.push('-');
    }
    let backup = journal::backup_folder(native, &stamp);
    let mut steps = Vec::new();
    for (at, out) in planned.files.iter().enumerate() {
        let target = native.join(files::plain(&out.rel)?);
        let before = if target.exists() {
            let bytes = files::read(&target, u64::MAX)?.unwrap_or_default();
            files::write(&backup.join(&out.rel), &bytes)?;
            Some(sha(&bytes))
        } else {
            None
        };
        files::write(&journal::staged_out(native, at), &out.bytes)?;
        steps.push(Step {
            rel: out.rel.clone(),
            before,
            after: sha(&out.bytes),
        });
    }
    if !planned.missions.is_empty() {
        let database = native.join("missions").join("missions.sqlite");
        if let Some(bytes) = files::read(&database, u64::MAX)? {
            files::write(&backup.join("missions").join("missions.sqlite"), &bytes)?;
        }
        let rows: Vec<Value> = planned
            .missions
            .iter()
            .map(plan::missions::Row::to_json)
            .collect();
        files::write(
            &journal::staged_missions(native),
            Value::Array(rows).to_string().as_bytes(),
        )?;
    }
    files::write(
        &backup.join("imported-from.txt"),
        b"Files as they were before the import from Dawsha.\n",
    )?;
    let mut record = Journal {
        state: APPLYING.into(),
        stamp,
        steps,
        missions: planned
            .missions
            .iter()
            .map(|row| (row.id.clone(), sha(row.body.as_bytes())))
            .collect(),
    };
    let earlier = files::read(&journal::path(native), files::JSON_MAX)?;
    journal::save(native, &record)?;
    match journal::run(native, &record, limit) {
        Ok(_) if limit <= record.steps.len() => Err("Stopped.".into()),
        Ok(changed) => {
            record.state = DONE.into();
            journal::save(native, &record)?;
            journal::clear_staging(native);
            outcome.notes.extend(changed);
            outcome.backup = Some(backup);
            Ok(outcome)
        }
        Err(why) => {
            journal::undo(native)?;
            if let Some(earlier) = earlier {
                files::write(&journal::path(native), &earlier)?;
            }
            Err(format!("{why} Nothing was changed."))
        }
    }
}
