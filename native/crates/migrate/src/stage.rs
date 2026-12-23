//! Copies the ticked stores into a staging folder, with a manifest of sizes and checksums, and reads every
//! copy back before anything is merged.

use crate::files::{self, read, sha, JSON_MAX};
use crate::plan::source_files;
use crate::{Kind, Scan};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const HISTORY_TOTAL_MAX: u64 = 512 * 1024 * 1024;

/// The copies a merge works from. The released profile is not read again after this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub(crate) folder: PathBuf,
    pub(crate) kinds: Vec<Kind>,
    /// Stores that could not be copied, each with its reason.
    pub skipped: Vec<String>,
    pub running: bool,
}

pub(crate) fn staging(native: &Path) -> PathBuf {
    native.join("import").join("staging")
}

/// Copies the ticked stores of `scan` into `native`'s staging folder.
pub fn stage(scan: &Scan, kinds: &[Kind], native: &Path) -> Result<Staged, String> {
    if native.starts_with(&scan.source) {
        return Err("The native data folder is inside Dawsha's folder.".into());
    }
    if crate::journal::load(native)?.is_some_and(|j| j.state != crate::journal::DONE) {
        return Err("An earlier import stopped. Start Dawsha Native again to finish it.".into());
    }
    let folder = staging(native);
    if folder.exists() {
        fs::remove_dir_all(&folder).map_err(|_| "The old staging folder could not be cleared.")?;
    }
    let mut manifest = Vec::new();
    let mut skipped = Vec::new();
    let mut copied = Vec::new();
    let mut total = 0;
    let mut wanted: Vec<(Kind, String, u64)> = Vec::new();
    if kinds.iter().any(|k| k.in_settings()) {
        wanted.push((Kind::Preferences, "settings.json".into(), JSON_MAX));
    }
    for kind in kinds.iter().filter(|k| !k.in_settings()) {
        for (rel, max) in source_files(&scan.source, *kind) {
            wanted.push((*kind, rel, max));
        }
    }
    for (kind, rel, max) in wanted {
        let bytes = match read(&scan.source.join(&rel), max) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => continue,
            Err(why) => {
                skipped.push(why);
                continue;
            }
        };
        total += bytes.len() as u64;
        if kind == Kind::FileVersions && total > HISTORY_TOTAL_MAX {
            skipped.push("Some file versions were left out: the history is too large.".into());
            break;
        }
        let target = folder.join("source").join(files::plain(&rel)?);
        files::write(&target, &bytes)?;
        let checksum = sha(&bytes);
        if files::sha_of(&target)?.as_deref() != Some(checksum.as_str()) {
            return Err(format!(
                "The copy of {rel} does not match. Nothing was changed."
            ));
        }
        manifest.push(json!({"file": rel, "bytes": bytes.len(), "sha256": checksum}));
        if !copied.contains(&kind) {
            copied.push(kind);
        }
    }
    let counts: Vec<Value> = scan
        .items
        .iter()
        .filter(|item| kinds.contains(&item.kind))
        .map(|item| json!({"store": item.kind.label(), "count": item.count}))
        .collect();
    let manifest = json!({
        "version": 1,
        "source": scan.source.display().to_string(),
        "running": scan.running,
        "counts": counts,
        "files": manifest,
    });
    files::write(
        &folder.join("manifest.json"),
        manifest.to_string().as_bytes(),
    )?;
    Ok(Staged {
        folder,
        kinds: kinds.to_vec(),
        skipped,
        running: scan.running,
    })
}
