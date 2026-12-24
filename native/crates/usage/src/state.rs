//! What the followers of session logs keep between runs of the app, so that a restart goes on
//! from where a long log was read up to. A state file holds numbers only: an offset, totals and
//! hashes, with the folder and session id usage is grouped by. No line of a log is ever in it.
//! A file that is damaged, of another version or of another log is not used.
use crate::atomic::write_atomic;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Logs shorter than this are read again after a restart: that is cheaper than keeping a file.
const KEPT_FROM: u64 = 4 * 1024 * 1024;
const EVERY: Duration = Duration::from_secs(60);
/// The most one log's state may take; a longer one is not kept.
const FILE_MAX: usize = 16 * 1024 * 1024;
/// The most the whole folder may take; the files written longest ago go first.
const FOLDER_MAX: u64 = 64 * 1024 * 1024;
const VERSION: u32 = 1;

/// Where the followers keep their state, and how often.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keep {
    pub dir: PathBuf,
    /// Only logs at least this long are kept.
    pub min_bytes: u64,
    /// The least time between two writes for one log.
    pub every: Duration,
}

impl Keep {
    /// The usual keeping in `dir`: logs from 4 MB, each written at most once a minute.
    pub fn in_dir(dir: PathBuf) -> Self {
        Self {
            dir,
            min_bytes: KEPT_FROM,
            every: EVERY,
        }
    }

    /// Whether a log of `size` bytes last written at `saved` is due to be written again.
    pub fn due(&self, size: u64, saved: Option<Instant>) -> bool {
        size >= self.min_bytes && saved.is_none_or(|at| at.elapsed() >= self.every)
    }

    fn file(&self, kind: &str, log: &Path) -> PathBuf {
        let name = hash64(log.to_string_lossy().as_bytes());
        self.dir.join(format!("{kind}-{name:016x}.bin"))
    }

    /// The state kept for `log` by the follower named `kind`, when it is whole and of this version.
    pub fn load(&self, kind: &str, log: &Path) -> Option<Vec<u8>> {
        let path = self.file(kind, log);
        let size = std::fs::metadata(&path).ok()?.len();
        if size > FILE_MAX as u64 + 64 {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        let (body, sum) = bytes.split_at_checked(bytes.len().checked_sub(8)?)?;
        let mut reader = Reader::new(body);
        let whole = reader.u32()? == VERSION
            && reader.text()? == kind
            && u64::from_le_bytes(sum.try_into().ok()?) == hash64(body);
        whole.then(|| reader.rest().to_vec())
    }

    /// Replaces the state kept for `log` in one step. A state too long to keep is left out.
    pub fn store(&self, kind: &str, log: &Path, state: &[u8]) {
        if state.len() > FILE_MAX {
            return;
        }
        let mut writer = Writer::default();
        writer.u32(VERSION);
        writer.text(kind);
        writer.bytes.extend_from_slice(state);
        let sum = hash64(&writer.bytes);
        writer.u64(sum);
        let path = self.file(kind, log);
        if std::fs::create_dir_all(&self.dir).is_ok() {
            self.make_room(&path, writer.bytes.len() as u64);
            // A state that cannot be written only costs a full read after the next start.
            let _ = write_atomic(&path, &writer.bytes);
        }
    }

    /// Removes the files written longest ago until `incoming` more bytes fit in the folder.
    fn make_room(&self, keep: &Path, incoming: u64) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<_> = entries
            .flatten()
            .filter(|entry| entry.path() != keep)
            .filter_map(|entry| {
                let meta = entry.metadata().ok().filter(|meta| meta.is_file())?;
                Some((meta.modified().ok()?, meta.len(), entry.path()))
            })
            .collect();
        files.sort();
        let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
        for (_, size, path) in files {
            if total + incoming <= FOLDER_MAX {
                break;
            }
            if std::fs::remove_file(path).is_ok() {
                total -= size;
            }
        }
    }
}

/// A hash that stays the same from one build of the app to the next (FNV-1a).
pub fn hash64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Writes numbers and short texts one after another.
#[derive(Debug, Default)]
pub struct Writer {
    pub bytes: Vec<u8>,
}

impl Writer {
    pub fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn i64(&mut self, value: i64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn f64(&mut self, value: f64) {
        self.u64(value.to_bits());
    }

    pub fn text(&mut self, value: &str) {
        self.u32(u32::try_from(value.len()).unwrap_or(0));
        if u32::try_from(value.len()).is_ok() {
            self.bytes.extend_from_slice(value.as_bytes());
        }
    }

    pub fn maybe_text(&mut self, value: Option<&str>) {
        self.u32(u32::from(value.is_some()));
        if let Some(value) = value {
            self.text(value);
        }
    }
}

/// Reads what a [`Writer`] wrote; anything cut short or out of place reads as nothing.
#[derive(Debug)]
pub struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.bytes.split_at_checked(count)?;
        self.bytes = rest;
        Some(taken)
    }

    pub fn rest(&self) -> &'a [u8] {
        self.bytes
    }

    /// Whether everything was read.
    pub fn done(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    pub fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    pub fn i64(&mut self) -> Option<i64> {
        Some(i64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    pub fn f64(&mut self) -> Option<f64> {
        self.u64().map(f64::from_bits)
    }

    pub fn text(&mut self) -> Option<String> {
        let length = usize::try_from(self.u32()?).ok()?;
        String::from_utf8(self.take(length)?.to_vec()).ok()
    }

    pub fn maybe_text(&mut self) -> Option<Option<String>> {
        match self.u32()? {
            0 => Some(None),
            1 => self.text().map(Some),
            _ => None,
        }
    }

    /// A count of items that each take at least `each` bytes: never more than what is left holds.
    pub fn count(&mut self, each: usize) -> Option<usize> {
        let count = usize::try_from(self.u64()?).ok()?;
        (count.checked_mul(each.max(1))? <= self.bytes.len()).then_some(count)
    }
}
