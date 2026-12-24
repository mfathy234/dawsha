//! Follows a session file as it grows: each read gives only the whole lines appended since the
//! last one, streamed, so a very long log is passed over once and never held in memory.
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{Duration, SystemTime};

/// The first bytes of a file, kept to tell that another file took its place.
const HEAD_BYTES: usize = 128;
/// A pass longer than this rests between pieces, so a first pass over a huge log stays in the background.
const LONG_PASS: u64 = 32 * 1024 * 1024;
const PIECE: u64 = 8 * 1024 * 1024;
const REST: Duration = Duration::from_millis(2);

/// What takes the lines of a followed file.
pub trait Lines {
    /// The file is read from its start: what was taken before no longer counts.
    fn restart(&mut self);
    /// One whole line, without its line end.
    fn line(&mut self, line: &str);
}

/// What one read did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TailRead {
    /// Bytes read from the file's lines.
    pub bytes: u64,
    /// The file was read from its start: it is new, shorter than before, or another file.
    pub restarted: bool,
}

/// Where a file was read up to. It keeps no text of the file but its first bytes.
#[derive(Debug, Clone, Default)]
pub struct Tail {
    /// The end of the last whole line taken.
    offset: u64,
    size: u64,
    modified: Option<SystemTime>,
    head: Vec<u8>,
    seen: bool,
}

fn head_of(file: &mut File, bytes: usize) -> io::Result<Vec<u8>> {
    let mut head = Vec::with_capacity(bytes);
    file.seek(SeekFrom::Start(0))?;
    file.by_ref().take(bytes as u64).read_to_end(&mut head)?;
    Ok(head)
}

impl Tail {
    /// Whether the file is as the last read left it, asked without opening it.
    pub fn unchanged(&self, path: &Path) -> bool {
        fs::metadata(path).is_ok_and(|meta| {
            self.seen && meta.len() == self.size && meta.modified().ok() == self.modified
        })
    }

    /// Gives `to` the whole lines appended since the last read. A file that is unchanged is not
    /// opened; one that shrank or whose first bytes changed is read again from its start.
    pub fn read(&mut self, path: &Path, to: &mut dyn Lines) -> io::Result<TailRead> {
        let meta = fs::metadata(path)?;
        let (size, modified) = (meta.len(), meta.modified().ok());
        if self.seen && size == self.size && modified == self.modified {
            return Ok(TailRead::default());
        }
        let mut file = File::open(path)?;
        let same =
            self.seen && size >= self.offset && head_of(&mut file, self.head.len())? == self.head;
        if !same {
            to.restart();
            self.offset = 0;
            self.head = head_of(&mut file, HEAD_BYTES)?;
        } else if self.head.len() < HEAD_BYTES {
            self.head = head_of(&mut file, HEAD_BYTES)?;
        }
        let from = self.offset;
        file.seek(SeekFrom::Start(from))?;
        self.offset = take_lines(file, from, size, to)?;
        self.size = size;
        self.modified = modified;
        self.seen = true;
        Ok(TailRead {
            bytes: self.offset - from,
            restarted: !same,
        })
    }
}

/// Reads the lines from `from` up to `size` and returns where the last whole one ended. A last
/// line with no line end is taken only when it is a whole record; a half-written one waits.
fn take_lines(file: File, from: u64, size: u64, to: &mut dyn Lines) -> io::Result<u64> {
    let long = size.saturating_sub(from) > LONG_PASS;
    let mut reader = BufReader::with_capacity(256 * 1024, file.take(size.saturating_sub(from)));
    let mut buffer = Vec::new();
    let mut at = from;
    let mut rested = from;
    loop {
        buffer.clear();
        let read = reader.read_until(b'\n', &mut buffer)? as u64;
        if read == 0 {
            return Ok(at);
        }
        let ended = buffer.last() == Some(&b'\n');
        if ended {
            buffer.pop();
        }
        if buffer.last() == Some(&b'\r') {
            buffer.pop();
        }
        let line = String::from_utf8_lossy(&buffer);
        if !ended && serde_json::from_str::<serde_json::Value>(&line).is_err() {
            return Ok(at);
        }
        to.line(&line);
        at += read;
        if long && at - rested >= PIECE {
            rested = at;
            std::thread::sleep(REST);
        }
    }
}
