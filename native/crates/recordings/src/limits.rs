//! The recording limits a person chose, and the careful clean-up that follows them. The folder is shared with the
//! released app, so only finished recordings whose name, sidecar and header all agree are ever deleted.

use crate::format::{
    is_day_folder, is_recording_id, recording_id, RecordingMeta, DAY_MS, MEGABYTE,
};
use crate::retention::{select_retention, RetentionEntry};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The settings key the window writes and the supervisor reads.
pub const KEY: &str = "recordingLimits";
pub const DEFAULT_KEEP_DAYS: u32 = 14;
pub const DEFAULT_MEGABYTES: u32 = 1024;
pub const KEEP_DAYS_RANGE: (u32, u32) = (1, 365);
pub const MEGABYTES_RANGE: (u32, u32) = (50, 51_200);
/// A file written this lately may still be open in the released app.
const RECENT_MS: i64 = 10 * 60 * 1000;
const HEADER_MAX: u64 = 4096;
const SIDECAR_MAX: u64 = 64 * 1024;

/// A limit the person did not choose is `None` and removes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    pub keep_days: Option<u32>,
    pub max_megabytes: Option<u32>,
}

impl Limits {
    pub fn parse(value: Option<&Value>) -> Self {
        let number = |key: &str, (min, max): (u32, u32)| {
            value
                .and_then(|v| v.get(key))
                .and_then(Value::as_u64)
                .map(|n| n.clamp(u64::from(min), u64::from(max)) as u32)
        };
        Self {
            keep_days: number("keepDays", KEEP_DAYS_RANGE),
            max_megabytes: number("maxMegabytes", MEGABYTES_RANGE),
        }
    }

    pub fn to_value(self) -> Value {
        let mut value = json!({});
        if let Some(days) = self.keep_days {
            value["keepDays"] = days.into();
        }
        if let Some(megabytes) = self.max_megabytes {
            value["maxMegabytes"] = megabytes.into();
        }
        value
    }

    pub fn any(self) -> bool {
        self.keep_days.is_some() || self.max_megabytes.is_some()
    }

    /// The limits in a settings file. A missing or unreadable file has none.
    pub fn read_from(settings: &Path) -> Self {
        let value = fs::read_to_string(settings)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        Self::parse(value.as_ref().and_then(|v| v.get(KEY)))
    }
}

/// One recording the clean-up may look at.
struct Found {
    entry: RetentionEntry,
    cast: PathBuf,
    sidecar: PathBuf,
    /// Not being written: ended, and untouched for a while.
    finished: bool,
}

/// What a clean-up would delete.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub ids: Vec<String>,
    pub bytes: u64,
}

fn real(path: &Path) -> Option<fs::Metadata> {
    fs::symlink_metadata(path)
        .ok()
        .filter(|meta| !meta.file_type().is_symlink())
}

fn modified_ms(meta: &fs::Metadata) -> Option<i64> {
    let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

fn has_header(cast: &Path) -> bool {
    let Ok(file) = fs::File::open(cast) else {
        return false;
    };
    let mut line = String::new();
    if BufReader::new(file.take(HEADER_MAX))
        .read_line(&mut line)
        .is_err()
    {
        return false;
    }
    serde_json::from_str::<Value>(line.trim_end())
        .ok()
        .is_some_and(|header| header.get("version").and_then(Value::as_u64) == Some(2))
}

fn found(folder: &Path, day: &str, stem: &str, now: i64) -> Option<Found> {
    let id = format!("{day}/{stem}");
    if !is_recording_id(&id) {
        return None;
    }
    let cast = folder.join(format!("{stem}.cast"));
    let sidecar = folder.join(format!("{stem}.json"));
    let cast_meta = real(&cast).filter(fs::Metadata::is_file)?;
    let side_meta = real(&sidecar).filter(|meta| meta.is_file() && meta.len() <= SIDECAR_MAX)?;
    let meta = RecordingMeta::from_json(&fs::read_to_string(&sidecar).ok()?, &id)?;
    // The name is made from the terminal and the start time, whichever day folder the zone gave it.
    let named = recording_id(&meta.terminal_id, meta.started_at);
    if named.split_once('/').map(|(_, name)| name) != Some(stem) || !has_header(&cast) {
        return None;
    }
    let updated = modified_ms(&cast_meta)?.max(modified_ms(&side_meta)?);
    Some(Found {
        entry: RetentionEntry {
            id,
            bytes: cast_meta.len().saturating_add(side_meta.len()),
            updated_at: updated,
        },
        cast,
        sidecar,
        finished: meta.ended_at.is_some() && updated <= now - RECENT_MS && meta.started_at <= now,
    })
}

fn scan(root: &Path, now: i64) -> Vec<Found> {
    if !dawsha_core::local_path::is_local(root) || !real(root).is_some_and(|meta| meta.is_dir()) {
        return Vec::new();
    }
    let mut all = Vec::new();
    for day in fs::read_dir(root).into_iter().flatten().flatten() {
        let Ok(day_name) = day.file_name().into_string() else {
            continue;
        };
        let folder = day.path();
        if !is_day_folder(&day_name) || !real(&folder).is_some_and(|meta| meta.is_dir()) {
            continue;
        }
        for file in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let Ok(name) = file.file_name().into_string() else {
                continue;
            };
            if let Some(stem) = name.strip_suffix(".json") {
                all.extend(found(&folder, &day_name, stem, now));
            }
        }
    }
    all
}

fn chosen(found: &[Found], now: i64, limits: Limits, live: &HashSet<String>) -> Vec<String> {
    let entries: Vec<RetentionEntry> = found.iter().map(|f| f.entry.clone()).collect();
    let protected: HashSet<String> = found
        .iter()
        .filter(|f| !f.finished || live.contains(&f.entry.id))
        .map(|f| f.entry.id.clone())
        .collect();
    let keep_days = limits
        .keep_days
        .map_or(now / DAY_MS + 1, |days| i64::from(days));
    let max_bytes = limits
        .max_megabytes
        .map_or(u64::MAX, |mb| u64::from(mb) * MEGABYTE);
    select_retention(&entries, now, keep_days, max_bytes, &protected)
}

/// What [`clean`] would delete now.
pub fn plan(root: &Path, now: i64, limits: Limits, live: &HashSet<String>) -> Plan {
    if !limits.any() {
        return Plan::default();
    }
    let all = scan(root, now);
    let ids = chosen(&all, now, limits, live);
    let bytes = all
        .iter()
        .filter(|f| ids.contains(&f.entry.id))
        .fold(0u64, |sum, f| sum.saturating_add(f.entry.bytes));
    Plan { ids, bytes }
}

/// Deletes what the chosen limits no longer keep and returns the ids. Nothing happens without a chosen limit.
pub fn clean(root: &Path, now: i64, limits: Limits, live: &HashSet<String>) -> Vec<String> {
    if !limits.any() {
        return Vec::new();
    }
    let all = scan(root, now);
    let ids = chosen(&all, now, limits, live);
    let mut removed = Vec::new();
    for f in all.iter().filter(|f| ids.contains(&f.entry.id)) {
        let still_files = [&f.cast, &f.sidecar]
            .into_iter()
            .all(|path| real(path).is_some_and(|meta| meta.is_file()));
        if still_files && fs::remove_file(&f.cast).is_ok() && fs::remove_file(&f.sidecar).is_ok() {
            removed.push(f.entry.id.clone());
            // Only an empty folder goes.
            if let Some(folder) = f.cast.parent() {
                let _ = fs::remove_dir(folder);
            }
        }
    }
    removed
}
