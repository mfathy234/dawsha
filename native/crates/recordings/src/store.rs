//! Lists, reads, deletes and ages out the recordings in the recordings folder. Cleanup is best effort:
//! a file that cannot be changed is skipped, as the Electron app skips it.

use crate::format::{is_day_folder, is_recording_id, RecordingMeta, DAY_MS, MAX_READ_BYTES};
use crate::retention::{select_retention, RetentionEntry};
use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// How long recordings are kept and how much they may total.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retention {
    /// Recordings older than this many days are deleted.
    pub keep_days: i64,
    /// Oldest recordings are deleted until the total fits this many bytes.
    pub max_bytes: u64,
}

/// A recording found on disk.
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    /// The sidecar.
    pub meta: RecordingMeta,
    /// Size of the cast file.
    pub cast_bytes: u64,
    /// Cast plus sidecar bytes.
    pub total_bytes: u64,
    /// Newest file time in milliseconds.
    pub updated_at: i64,
}

/// A recording as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// The sidecar.
    pub meta: RecordingMeta,
    /// Size of the cast file.
    pub bytes: u64,
    /// True while the recorder still has the recording open.
    pub live: bool,
}

/// Count and total size of every recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    /// Number of recordings.
    pub count: usize,
    /// Total bytes of every recording.
    pub bytes: u64,
}

/// Why a recording cannot be read.
#[derive(Debug)]
pub enum ReadError {
    /// The id is not a recording id, so it could point outside the folder.
    UnknownRecording,
    /// The cast file is gone or cannot be read.
    Unavailable,
    /// The cast file is over the replay limit.
    TooLarge,
    /// Reading failed for another reason.
    Io(io::Error),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::UnknownRecording => write!(f, "Unknown recording."),
            ReadError::Unavailable => write!(f, "This recording is no longer available."),
            ReadError::TooLarge => write!(f, "This recording is too large to replay."),
            ReadError::Io(error) => write!(f, "Could not read the recording: {error}"),
        }
    }
}

impl std::error::Error for ReadError {}

/// The recordings folder and what can be done to it.
pub struct RecordingStore {
    root: PathBuf,
}

impl RecordingStore {
    /// A store over `root`. The folder does not have to exist yet.
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// The folder recordings are written to.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Creates the recordings folder if needed and returns it.
    pub fn ensure_root(&self) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.root)?;
        Ok(self.root.clone())
    }

    /// Every readable recording on disk, in no particular order.
    pub fn scan(&self) -> Vec<Stored> {
        let mut found = Vec::new();
        for day in day_folders(&self.root) {
            for name in names_in(&self.root.join(&day)) {
                let Some(stem) = name.strip_suffix(".json") else {
                    continue;
                };
                let id = format!("{day}/{stem}");
                if let Some(stored) = self.load(&id) {
                    found.push(stored);
                }
            }
        }
        found
    }

    /// Recordings newest first. `live` holds the ids still being recorded.
    pub fn list(&self, live: &HashSet<String>) -> Vec<Summary> {
        let mut listed: Vec<Summary> = self
            .scan()
            .into_iter()
            .map(|stored| Summary {
                live: live.contains(&stored.meta.id),
                bytes: stored.cast_bytes,
                meta: stored.meta,
            })
            .collect();
        listed.sort_by_key(|entry| std::cmp::Reverse(entry.meta.started_at));
        listed
    }

    /// Count and total bytes of every recording.
    pub fn stats(&self) -> Stats {
        let stored = self.scan();
        Stats {
            count: stored.len(),
            bytes: stored
                .iter()
                .fold(0, |sum, entry| sum.saturating_add(entry.total_bytes)),
        }
    }

    /// The cast text of a recording. Refuses ids that are not recording ids and files over the replay limit.
    pub fn read(&self, id: &str) -> Result<String, ReadError> {
        if !is_recording_id(id) {
            return Err(ReadError::UnknownRecording);
        }
        let path = self.root.join(format!("{id}.cast"));
        let (bytes, _) = file_info(&path).ok_or(ReadError::Unavailable)?;
        if bytes > MAX_READ_BYTES {
            return Err(ReadError::TooLarge);
        }
        let raw = fs::read(&path).map_err(ReadError::Io)?;
        Ok(String::from_utf8_lossy(&raw).into_owned())
    }

    /// Deletes the named recordings and returns how many were removed. Invalid ids are skipped.
    pub fn remove(&self, ids: &[String]) -> usize {
        let mut removed = 0;
        for id in ids.iter().filter(|id| is_recording_id(id)) {
            let cast = remove_if_present(&self.root.join(format!("{id}.cast")));
            let sidecar = remove_if_present(&self.root.join(format!("{id}.json")));
            if cast.and(sidecar).is_ok() {
                removed += 1;
            }
        }
        self.prune_empty_folders();
        removed
    }

    /// Deletes every recording that is not live and returns how many were removed.
    pub fn delete_all(&self, live: &HashSet<String>) -> usize {
        let ids: Vec<String> = self
            .scan()
            .into_iter()
            .map(|stored| stored.meta.id)
            .filter(|id| !live.contains(id))
            .collect();
        self.remove(&ids)
    }

    /// Closes orphaned recordings, removes stray casts past the keep window, and deletes what the retention
    /// rules pick. Recordings that started after `now` are left alone. Returns the ids it deleted.
    pub fn cleanup(&self, now: i64, retention: Retention, live: &HashSet<String>) -> Vec<String> {
        let stored: Vec<Stored> = self
            .scan()
            .into_iter()
            .filter(|entry| entry.meta.started_at <= now)
            .collect();
        self.finish_orphans(&stored, live);
        self.remove_orphan_casts(now, retention.keep_days);
        let entries: Vec<RetentionEntry> = stored
            .iter()
            .map(|entry| RetentionEntry {
                id: entry.meta.id.clone(),
                bytes: entry.total_bytes,
                updated_at: entry.updated_at,
            })
            .collect();
        let doomed: Vec<String> = select_retention(
            &entries,
            now,
            retention.keep_days,
            retention.max_bytes,
            live,
        )
        .into_iter()
        .filter(|id| !live.contains(id))
        .collect();
        self.remove(&doomed);
        doomed
    }

    fn load(&self, id: &str) -> Option<Stored> {
        let sidecar_path = self.root.join(format!("{id}.json"));
        let meta = RecordingMeta::from_json(&read_text(&sidecar_path)?, id)?;
        let (cast_bytes, cast_mtime) = file_info(&self.root.join(format!("{id}.cast")))?;
        let (sidecar_bytes, sidecar_mtime) = file_info(&sidecar_path)?;
        Some(Stored {
            meta,
            cast_bytes,
            total_bytes: cast_bytes.saturating_add(sidecar_bytes),
            updated_at: cast_mtime.max(sidecar_mtime),
        })
    }

    fn finish_orphans(&self, stored: &[Stored], live: &HashSet<String>) {
        for entry in stored {
            if entry.meta.ended_at.is_some() || live.contains(&entry.meta.id) {
                continue;
            }
            let mut meta = entry.meta.clone();
            meta.ended_at = Some(meta.started_at.max(entry.updated_at));
            let path = self.root.join(format!("{}.json", meta.id));
            let _ = fs::write(path, meta.to_json());
        }
    }

    fn remove_orphan_casts(&self, now: i64, keep_days: i64) {
        let cutoff = now - keep_days * DAY_MS;
        for day in day_folders(&self.root) {
            let folder = self.root.join(&day);
            let names = names_in(&folder);
            for name in &names {
                let Some(stem) = name.strip_suffix(".cast") else {
                    continue;
                };
                if names.contains(&format!("{stem}.json")) {
                    continue;
                }
                let path = folder.join(name);
                if file_info(&path).is_some_and(|(_, mtime)| mtime < cutoff) {
                    let _ = remove_if_present(&path);
                }
            }
        }
        self.prune_empty_folders();
    }

    fn prune_empty_folders(&self) {
        for day in day_folders(&self.root) {
            let folder = self.root.join(&day);
            if fs::read_dir(&folder).is_ok_and(|mut entries| entries.next().is_none()) {
                let _ = fs::remove_dir(&folder);
            }
        }
    }
}

fn day_folders(root: &Path) -> Vec<String> {
    names_in(root)
        .into_iter()
        .filter(|name| is_day_folder(name))
        .collect()
}

fn names_in(folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

fn read_text(path: &Path) -> Option<String> {
    fs::read(path)
        .ok()
        .map(|raw| String::from_utf8_lossy(&raw).into_owned())
}

/// Size in bytes and modification time in milliseconds.
fn file_info(path: &Path) -> Option<(u64, i64)> {
    let metadata = fs::metadata(path).ok()?;
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0);
    Some((metadata.len(), mtime))
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
