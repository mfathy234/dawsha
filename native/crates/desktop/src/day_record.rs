//! The file behind "The day in 30 seconds": one small file a day, one line per change. A line holds a session's
//! name, project, agent, state and the time, or what was merged. Nothing else is written here.

use chrono::{Duration, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The record's own folder in the data folder.
pub const FOLDER: &str = "day";
/// How many days are kept, today included.
pub const KEPT_DAYS: i64 = 30;
/// The most of one day's file that is read.
const MOST: u64 = 8 * 1024 * 1024;

/// How a session stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stretch {
    Working,
    Needs,
    Finished,
    Resting,
}

/// One line of the file. `t` is Unix time in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum Entry {
    /// Recording began; what stood open before is not known past the line before this one.
    Open {
        t: i64,
    },
    /// Recording stopped.
    Close {
        t: i64,
    },
    State {
        t: i64,
        id: String,
        s: Stretch,
        name: String,
        project: String,
        agent: String,
    },
    /// The session was closed.
    End {
        t: i64,
        id: String,
    },
    Merge {
        t: i64,
        number: u64,
        title: String,
    },
}

impl Entry {
    pub fn time(&self) -> i64 {
        match self {
            Entry::Open { t }
            | Entry::Close { t }
            | Entry::State { t, .. }
            | Entry::End { t, .. }
            | Entry::Merge { t, .. } => *t,
        }
    }
}

pub fn file_name(date: NaiveDate) -> String {
    format!("day-{}.jsonl", date.format("%Y-%m-%d"))
}

/// The day of a file of this record; none for any other name.
pub fn date_of(name: &str) -> Option<NaiveDate> {
    let day = name.strip_prefix("day-")?.strip_suffix(".jsonl")?;
    let date = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    (file_name(date) == name).then_some(date)
}

/// The local date a moment falls on.
pub fn local_date(ms: i64) -> Option<NaiveDate> {
    let at = Local.timestamp_millis_opt(ms).single()?;
    Some(at.date_naive())
}

fn midnight(date: NaiveDate) -> Option<i64> {
    // Where the clocks jump forward at midnight, the day starts an hour later.
    [0, 1].into_iter().find_map(|hour| {
        let naive = date.and_hms_opt(hour, 0, 0)?;
        let at = Local.from_local_datetime(&naive).earliest()?;
        Some(at.timestamp_millis())
    })
}

/// The first moment of a local day and of the next one, as the time zone is now.
pub fn bounds(date: NaiveDate) -> Option<(i64, i64)> {
    Some((midnight(date)?, midnight(date.succ_opt()?)?))
}

/// The lines that read. A line cut short by a crash, or one of another shape, is left out.
pub fn parse(bytes: &[u8]) -> Vec<Entry> {
    bytes
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}

/// Whether the path is a folder itself, not a link to one.
fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|data| data.is_dir())
}

/// The record's files, oldest first. Links and other names are passed over.
pub fn days(folder: &Path) -> io::Result<Vec<(NaiveDate, PathBuf)>> {
    if !is_folder(folder) {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        if let Some(date) = entry.file_name().to_str().and_then(date_of) {
            found.push((date, entry.path()));
        }
    }
    found.sort();
    Ok(found)
}

/// The lines around a day: its own file and its neighbours', since the time zone may have changed since.
pub fn read_around(folder: &Path, date: NaiveDate) -> io::Result<Vec<Entry>> {
    let near = [date.pred_opt(), Some(date), date.succ_opt()];
    let mut entries = Vec::new();
    for (day, path) in days(folder)? {
        if near.contains(&Some(day)) {
            let mut bytes = Vec::new();
            fs::File::open(path)?.take(MOST).read_to_end(&mut bytes)?;
            entries.extend(parse(&bytes));
        }
    }
    Ok(entries)
}

/// Adds lines to a day's file, after ending a line a crash left cut.
pub fn append(folder: &Path, date: NaiveDate, entries: &[Entry]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let path = folder.join(file_name(date));
    let linked = fs::symlink_metadata(&path).is_ok_and(|data| !data.is_file());
    if !is_folder(folder) || linked {
        return Err(io::Error::other("the record's place is a link"));
    }
    let mut file = fs::OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(path)?;
    let mut bytes = Vec::new();
    if file.metadata()?.len() > 0 {
        let mut last = [0];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last != *b"\n" {
            bytes.push(b'\n');
        }
    }
    for entry in entries {
        serde_json::to_writer(&mut bytes, entry)?;
        bytes.push(b'\n');
    }
    file.write_all(&bytes)
}

/// Removes the files older than the days kept.
pub fn prune(folder: &Path, today: NaiveDate) -> io::Result<()> {
    let oldest = today - Duration::days(KEPT_DAYS - 1);
    for (date, path) in days(folder)? {
        if date < oldest {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// Removes every file of the record.
pub fn clear(folder: &Path) -> io::Result<()> {
    for (_, path) in days(folder)? {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("dawsha-day-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        path
    }

    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, day).unwrap()
    }

    #[test]
    fn a_line_cut_by_a_crash_is_left_out_and_the_next_one_is_kept() {
        let folder = folder("cut");
        append(&folder, date(2), &[Entry::Open { t: 1 }]).unwrap();
        let path = folder.join(file_name(date(2)));
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(br#"{"k":"clo"#).unwrap();
        append(&folder, date(2), &[Entry::Close { t: 3 }]).unwrap();
        let read = read_around(&folder, date(2)).unwrap();
        assert_eq!(read, [Entry::Open { t: 1 }, Entry::Close { t: 3 }]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_old_files_of_the_record_are_removed() {
        let folder = folder("old");
        let today = date(31);
        let old = today - Duration::days(KEPT_DAYS);
        append(&folder, old, &[Entry::Open { t: 1 }]).unwrap();
        append(&folder, today, &[Entry::Open { t: 2 }]).unwrap();
        fs::write(folder.join("day-2020-1-1.jsonl"), "kept").unwrap();
        fs::write(folder.join("notes.txt"), "kept").unwrap();
        prune(&folder, today).unwrap();
        assert!(!folder.join(file_name(old)).exists());
        assert!(folder.join(file_name(today)).exists());
        clear(&folder).unwrap();
        assert!(folder.join("notes.txt").exists());
        assert!(folder.join("day-2020-1-1.jsonl").exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
