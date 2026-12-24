//! Follows agent session logs. Claude and Codex logs only grow, so each read parses just the bytes added since the last
//! one; a log that shrank or was replaced is read again from the start. Each reader keeps its own cache, so parsers never mix.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Logs larger than this are read only from their last LOG_MAX_BYTES.
pub const LOG_MAX_BYTES: u64 = 8 * 1024 * 1024;
const MISS_TTL: Duration = Duration::from_secs(15);
const START_WINDOW: u64 = 65_536;
const CACHE_LIMIT: usize = 5;

/// The agent whose log a request reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LogAgent {
    Claude,
    Codex,
    Agy,
}

impl LogAgent {
    fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Agy => "agy",
        }
    }
}

/// Reads log text fed in whole lines and keeps its state between pieces.
pub trait LogParser<S> {
    fn feed(&mut self, text: &str);
    fn snapshot(&self) -> S;
}

/// Which session's log a reader wants, and the version it already holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRequest {
    pub agent: LogAgent,
    pub session_id: Option<String>,
    pub folder: String,
    pub version: Option<String>,
}

/// The answer to a log read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogResult<S> {
    Loaded {
        value: S,
        version: String,
        truncated: bool,
        modified_at: i64,
    },
    Unchanged,
    NoSession,
}

#[derive(Debug, Clone)]
struct Located {
    path: Option<PathBuf>,
    at: Instant,
}

struct Cached<S> {
    path: PathBuf,
    parser: Box<dyn LogParser<S>>,
    offset: u64,
    size: u64,
    mtime: i64,
    truncated: bool,
    version: u64,
    value: S,
}

/// Whole lines read from a log, and how many bytes they took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinesRead {
    /// The complete lines, as text.
    pub text: String,
    /// The bytes those lines took, including their line breaks.
    pub used: u64,
}

fn empty_read() -> LinesRead {
    LinesRead {
        text: String::new(),
        used: 0,
    }
}

/// Reads the bytes from `offset` up to `size`, cut at the last line break so a half-written line waits for the next read.
pub fn read_lines(path: &Path, offset: u64, size: u64) -> io::Result<LinesRead> {
    if size <= offset {
        return Ok(empty_read());
    }
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut buffer = Vec::new();
    file.take(size - offset).read_to_end(&mut buffer)?;
    let Some(end) = buffer.iter().rposition(|byte| *byte == b'\n') else {
        return Ok(empty_read());
    };
    Ok(LinesRead {
        text: String::from_utf8_lossy(&buffer[..=end]).into_owned(),
        used: u64::try_from(end + 1).unwrap_or(u64::MAX),
    })
}

/// Where reading a log starts: its beginning, or for a log over LOG_MAX_BYTES, the first whole line of its last LOG_MAX_BYTES.
pub fn start_offset(path: &Path, size: u64) -> io::Result<(u64, bool)> {
    if size <= LOG_MAX_BYTES {
        return Ok((0, false));
    }
    let from = size - LOG_MAX_BYTES;
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    let mut buffer = Vec::new();
    file.take(START_WINDOW.min(size - from))
        .read_to_end(&mut buffer)?;
    match buffer.iter().position(|byte| *byte == b'\n') {
        None => Ok((size, true)),
        Some(newline) => Ok((from + u64::try_from(newline).unwrap_or(0) + 1, true)),
    }
}

/// Feeds a parser the bytes from `offset` to `size` in pieces of about `chunk` bytes, each cut at a whole line.
/// Returns whether anything was fed and where the whole lines ended.
fn feed_from<S>(
    parser: &mut dyn LogParser<S>,
    path: &Path,
    offset: u64,
    size: u64,
    chunk: u64,
) -> io::Result<(bool, u64)> {
    let mut at = offset;
    let mut fed = false;
    while at < size {
        let mut read = read_lines(path, at, size.min(at.saturating_add(chunk)))?;
        if read.used == 0 && at.saturating_add(chunk) < size {
            read = read_lines(path, at, size)?;
        }
        if read.used == 0 {
            break;
        }
        parser.feed(&read.text);
        fed = true;
        at += read.used;
    }
    Ok((fed, at))
}

fn modified_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|span| i64::try_from(span.as_millis()).ok())
        .unwrap_or(0)
}

/// Keeps the `limit` most recently used entries of a map, each with the tick it was last used at.
fn remember<V>(
    map: &mut HashMap<String, (u64, V)>,
    tick: &mut u64,
    key: String,
    value: V,
    limit: usize,
) {
    *tick += 1;
    map.insert(key, (*tick, value));
    while map.len() > limit {
        let oldest = map
            .iter()
            .min_by_key(|(_, (used, _))| *used)
            .map(|(key, _)| key.clone());
        match oldest {
            Some(key) => {
                map.remove(&key);
            }
            None => break,
        }
    }
}

type LineFactory<S> = Box<dyn Fn(LogAgent) -> Box<dyn LogParser<S>>>;
type Locator = Box<dyn FnMut(&LogRequest) -> Option<PathBuf>>;

/// A reader of session logs with its own cache.
pub struct LogTail<S> {
    lines: LineFactory<S>,
    locate: Locator,
    miss_ttl: Duration,
    chunk_bytes: u64,
    located: HashMap<String, (u64, Located)>,
    parsed: HashMap<String, (u64, Cached<S>)>,
    counter: u64,
    tick: u64,
}

impl<S: Clone> LogTail<S> {
    /// A reader that makes parsers with `lines` and finds each session's log with `locate`.
    pub fn new(
        lines: impl Fn(LogAgent) -> Box<dyn LogParser<S>> + 'static,
        locate: impl FnMut(&LogRequest) -> Option<PathBuf> + 'static,
    ) -> Self {
        Self {
            lines: Box::new(lines),
            locate: Box::new(locate),
            miss_ttl: MISS_TTL,
            chunk_bytes: u64::MAX,
            located: HashMap::new(),
            parsed: HashMap::new(),
            counter: 0,
            tick: 0,
        }
    }

    /// How long a log that was not found stays not found before it is looked for again.
    pub fn with_miss_ttl(mut self, ttl: Duration) -> Self {
        self.miss_ttl = ttl;
        self
    }

    /// Feeds parsers at most this many bytes at a time, so a big log never sits in one buffer.
    pub fn with_chunk_bytes(mut self, bytes: u64) -> Self {
        self.chunk_bytes = bytes.max(1);
        self
    }

    /// Reads a session's log. `miss_ttl` overrides the reader's miss time for this one call.
    /// Calls take `&mut self`, so calls for one reader run one at a time.
    pub fn read(&mut self, request: &LogRequest, miss_ttl: Option<Duration>) -> LogResult<S> {
        let ttl = miss_ttl.unwrap_or(self.miss_ttl);
        let Some(path) = self.path_for(request, ttl) else {
            return LogResult::NoSession;
        };
        let Ok(meta) = fs::metadata(&path) else {
            return LogResult::NoSession;
        };
        let (size, mtime) = (meta.len(), modified_ms(&meta));
        let key = key_of(request);
        let cached = self.parsed.remove(&key).map(|(_, cached)| cached);
        let cached = match cached {
            Some(cached) if cached.path == path && cached.size == size && cached.mtime == mtime => {
                cached
            }
            previous => match self.refresh(request.agent, &path, previous, size, mtime) {
                Ok(cached) => cached,
                Err(_) => return LogResult::NoSession,
            },
        };
        let version = format!("{key}#{}", cached.version);
        let (value, truncated, modified_at) =
            (cached.value.clone(), cached.truncated, cached.mtime);
        remember(&mut self.parsed, &mut self.tick, key, cached, CACHE_LIMIT);
        if request.version.as_deref() == Some(version.as_str()) {
            return LogResult::Unchanged;
        }
        LogResult::Loaded {
            value,
            version,
            truncated,
            modified_at,
        }
    }

    fn path_for(&mut self, request: &LogRequest, ttl: Duration) -> Option<PathBuf> {
        let key = key_of(request);
        let now = Instant::now();
        match self.located.get(&key).map(|(_, known)| known.clone()) {
            Some(Located {
                path: Some(path), ..
            }) if path.is_file() => return Some(path),
            Some(Located { path: Some(_), .. }) => {
                self.located.remove(&key);
            }
            Some(Located { path: None, at }) if now.duration_since(at) < ttl => return None,
            _ => {}
        }
        let found = (self.locate)(request);
        remember(
            &mut self.located,
            &mut self.tick,
            key,
            Located {
                path: found.clone(),
                at: now,
            },
            CACHE_LIMIT,
        );
        found
    }

    fn refresh(
        &mut self,
        agent: LogAgent,
        path: &Path,
        cached: Option<Cached<S>>,
        size: u64,
        mtime: i64,
    ) -> io::Result<Cached<S>> {
        let (mut parser, start, truncated, prior) = match cached {
            Some(cached) if cached.path == path && size >= cached.offset => (
                cached.parser,
                cached.offset,
                cached.truncated,
                Some((cached.version, cached.value)),
            ),
            _ => {
                let (offset, truncated) = start_offset(path, size)?;
                ((self.lines)(agent), offset, truncated, None)
            }
        };
        let (fed, end) = feed_from(parser.as_mut(), path, start, size, self.chunk_bytes)?;
        self.counter += 1;
        let (version, value) = match prior {
            Some(kept) if !fed => kept,
            _ => (self.counter, parser.snapshot()),
        };
        Ok(Cached {
            path: path.to_path_buf(),
            parser,
            offset: end,
            size,
            mtime,
            truncated,
            version,
            value,
        })
    }
}

fn key_of(request: &LogRequest) -> String {
    format!(
        "{}:{}",
        request.agent.as_str(),
        request.session_id.as_deref().unwrap_or("")
    )
}
