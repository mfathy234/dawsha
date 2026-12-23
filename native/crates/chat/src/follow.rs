//! Follows one growing session log: each refresh reads only the new part, holds back a half-written line, and starts
//! over when the file was replaced or shortened.

use crate::reader::CUT_MARK;
use crate::transcript::LogReader;
use crate::Turn;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How many of the bytes already read are looked at again, to notice a file that was rewritten.
const CHECK_BYTES: u64 = 64;

/// One log being followed.
#[derive(Debug)]
pub struct Follower {
    agent: String,
    folder: String,
    path: PathBuf,
    max_bytes: usize,
    reader: LogReader,
    offset: u64,
    check: Vec<u8>,
    created: Option<SystemTime>,
}

impl Follower {
    /// A follower that has read nothing yet. `max_bytes` bounds each read.
    pub fn new(agent: &str, folder: &str, path: &Path, max_bytes: usize) -> Self {
        Self {
            agent: agent.to_string(),
            folder: folder.to_string(),
            path: path.to_path_buf(),
            max_bytes,
            reader: LogReader::new(agent, folder),
            offset: 0,
            check: Vec::new(),
            created: None,
        }
    }

    /// The turns kept from the log, oldest first.
    pub fn turns(&self) -> &[Turn] {
        self.reader.turns()
    }

    /// The kept turns, for work that is done once per turn such as reading a named picture.
    pub fn turns_mut(&mut self) -> &mut [Turn] {
        self.reader.turns_mut()
    }

    /// Frees the oldest pictures past the byte budget, after a caller has added some.
    pub fn bound_pictures(&mut self) {
        crate::reader::drop_old_pictures(self.reader.turns_mut());
    }

    /// Reads what the file gained. True when the turns may have changed.
    pub fn refresh(&mut self) -> io::Result<bool> {
        let mut file = File::open(&self.path)?;
        let metadata = file.metadata()?;
        let (size, created) = (metadata.len(), metadata.created().ok());
        let max = u64::try_from(self.max_bytes).unwrap_or(u64::MAX);
        let same = self.offset > 0
            && created == self.created
            && size >= self.offset
            && size - self.offset <= max
            && tail_of(&mut file, self.offset)? == self.check;
        if same && size == self.offset {
            return Ok(false);
        }
        if !same {
            self.reader = LogReader::new(&self.agent, &self.folder);
            self.offset = 0;
            self.created = created;
            if size > max {
                self.read_head(&mut file, max / 2)?;
                self.offset = line_start(&mut file, size - max / 2, size)?;
            }
        }
        self.read_from(&mut file, size)?;
        self.check = tail_of(&mut file, self.offset)?;
        Ok(true)
    }

    /// The start of a long log, then the mark for the part left out.
    fn read_head(&mut self, file: &mut File, length: u64) -> io::Result<()> {
        let bytes = range(file, 0, length)?;
        let end = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        self.reader.feed(&String::from_utf8_lossy(&bytes[..end]));
        self.reader.feed(CUT_MARK);
        Ok(())
    }

    fn read_from(&mut self, file: &mut File, size: u64) -> io::Result<()> {
        let bytes = range(file, self.offset, size.saturating_sub(self.offset))?;
        let mut end = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        // A last line without its break is taken only when it is already a whole record.
        if serde_json::from_slice::<serde_json::Value>(&bytes[end..]).is_ok_and(|v| v.is_object()) {
            end = bytes.len();
        }
        self.reader.feed(&String::from_utf8_lossy(&bytes[..end]));
        self.offset += u64::try_from(end).unwrap_or(0);
        Ok(())
    }
}

fn range(file: &mut File, from: u64, length: u64) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn tail_of(file: &mut File, offset: u64) -> io::Result<Vec<u8>> {
    let from = offset.saturating_sub(CHECK_BYTES);
    range(file, from, offset - from)
}

/// Where the first whole line at or after `from` begins.
fn line_start(file: &mut File, from: u64, size: u64) -> io::Result<u64> {
    let mut at = from;
    while at < size {
        let probe = range(file, at, 256 * 1024)?;
        if probe.is_empty() {
            break;
        }
        let step = probe.iter().position(|b| *b == b'\n');
        match step {
            Some(found) => return Ok(at + u64::try_from(found + 1).unwrap_or(0)),
            None => at += u64::try_from(probe.len()).unwrap_or(size),
        }
    }
    Ok(size)
}
