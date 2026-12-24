//! Records terminal sessions to `.cast` files. The supervisor feeds output, input and resizes in; output is
//! buffered and written on size, on a 250 ms gap, on `flush`, or when the session stops.

use crate::cast::{decode_utf8, event_line, header_line, resize_data, Marker};
use crate::clock::Clock;
use crate::format::{recording_id, RecordingMeta, MAX_RECORDING_BYTES, MAX_TITLE_CHARS};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Arc;

const FLUSH_INTERVAL_MS: u64 = 250;
const FLUSH_BYTES: usize = 64 * 1024;
const COALESCE_MS: u64 = 20;
const PROMPT_GAP_MS: u64 = 1000;

/// Terminal size in cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// Columns.
    pub cols: u32,
    /// Rows.
    pub rows: u32,
}

/// What the sidecar records about the pane a recording starts in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordingStart {
    /// Project the terminal belongs to, if any.
    pub project_id: Option<String>,
    /// Project name for the sidecar.
    pub project_name: String,
    /// Agent in the tab: `claude`, `codex`, `agy` or `shell`.
    pub agent: String,
    /// Pane title at start.
    pub title: String,
    /// Working folder at start.
    pub cwd: String,
}

struct Session {
    meta: RecordingMeta,
    cast_path: PathBuf,
    meta_path: PathBuf,
    base_ms: i64,
    pending: String,
    output: String,
    output_at: u64,
    written: u64,
    last_flush: u64,
    last_prompt: Option<u64>,
    paused: bool,
    carry: Vec<u8>,
}

impl Session {
    fn elapsed(&self, now: i64) -> u64 {
        u64::try_from((now - self.base_ms).max(0)).unwrap_or(0)
    }

    fn push_output(&mut self, now: i64, text: &str) {
        let at = self.elapsed(now);
        if !self.output.is_empty() && at.saturating_sub(self.output_at) < COALESCE_MS {
            self.output.push_str(text);
        } else {
            self.commit_output();
            self.output = text.to_string();
            self.output_at = at;
        }
    }

    fn commit_output(&mut self) {
        if self.output.is_empty() {
            return;
        }
        self.pending
            .push_str(&event_line(self.output_at, 'o', &self.output));
        self.output.clear();
    }

    fn append(&mut self, now: i64, kind: char, data: &str) {
        self.commit_output();
        self.pending
            .push_str(&event_line(self.elapsed(now), kind, data));
    }

    fn due(&self, now: i64) -> bool {
        self.pending.len() + self.output.len() >= FLUSH_BYTES
            || self.elapsed(now).saturating_sub(self.last_flush) >= FLUSH_INTERVAL_MS
    }

    /// Writes what is buffered. Returns true when the size cap was reached and the recording is truncated.
    fn flush(&mut self, now: i64) -> io::Result<bool> {
        self.commit_output();
        self.last_flush = self.elapsed(now);
        if self.pending.is_empty() {
            return Ok(false);
        }
        let bytes = u64::try_from(self.pending.len()).unwrap_or(u64::MAX);
        if self.written.saturating_add(bytes) > MAX_RECORDING_BYTES {
            self.truncate(now)?;
            return Ok(true);
        }
        append_file(&self.cast_path, self.pending.as_bytes())?;
        self.written = self.written.saturating_add(bytes);
        self.pending.clear();
        Ok(false)
    }

    fn truncate(&mut self, now: i64) -> io::Result<()> {
        self.pending.clear();
        self.output.clear();
        self.meta.end_reason = Some("size-limit".into());
        let marker = event_line(self.elapsed(now), 'm', Marker::Truncated.as_str());
        append_file(&self.cast_path, marker.as_bytes())
    }

    fn write_meta(&self) -> io::Result<()> {
        crate::format::write_meta_atomic(&self.meta_path, &self.meta.to_json())
    }
}

fn append_file(path: &PathBuf, bytes: &[u8]) -> io::Result<()> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(bytes)
}

fn first_error(results: Vec<io::Result<()>>) -> io::Result<()> {
    results.into_iter().collect()
}

/// Writes the recordings of open terminal sessions into `root`. Not thread-safe by itself: the supervisor
/// owns it and calls it from one place.
pub struct Recorder {
    root: PathBuf,
    clock: Arc<dyn Clock>,
    enabled: bool,
    sessions: HashMap<String, Session>,
}

impl Recorder {
    /// A recorder that writes into `root`. It records nothing until `set_enabled(true)`.
    pub fn new(root: PathBuf, clock: Arc<dyn Clock>) -> Self {
        Self {
            root,
            clock,
            enabled: false,
            sessions: HashMap::new(),
        }
    }

    /// Turns recording on or off. Turning it off ends each live session on its next output.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Ids of the recordings that are still open.
    pub fn active_ids(&self) -> HashSet<String> {
        self.sessions.values().map(|s| s.meta.id.clone()).collect()
    }

    /// Whether the terminal's recording is paused. `None` when the terminal is not recording.
    pub fn is_paused(&self, terminal_id: &str) -> Option<bool> {
        self.sessions.get(terminal_id).map(|s| s.paused)
    }

    /// Starts a recording for `terminal_id`, closing any earlier one. Returns the new id, or `None` when off.
    pub fn start(
        &mut self,
        terminal_id: &str,
        info: RecordingStart,
        size: Size,
    ) -> io::Result<Option<String>> {
        self.stop(terminal_id, None)?;
        if !self.enabled {
            return Ok(None);
        }
        let started_at = self.clock.wall_ms();
        let id = recording_id(terminal_id, started_at);
        let meta = RecordingMeta {
            id: id.clone(),
            terminal_id: terminal_id.to_string(),
            project_id: info.project_id,
            project_name: info.project_name,
            agent: info.agent,
            title: info.title,
            cwd: info.cwd,
            started_at,
            ended_at: None,
            exit_code: None,
            end_reason: None,
            cols: size.cols,
            rows: size.rows,
        };
        let cast_path = self.root.join(format!("{id}.cast"));
        let header = header_line(size.cols, size.rows, started_at, &meta.title);
        if let Some(day) = cast_path.parent() {
            fs::create_dir_all(day)?;
        }
        fs::write(&cast_path, &header)?;
        let session = Session {
            meta,
            cast_path,
            meta_path: self.root.join(format!("{id}.json")),
            base_ms: self.clock.monotonic_ms(),
            pending: String::new(),
            output: String::new(),
            output_at: 0,
            written: u64::try_from(header.len()).unwrap_or(0),
            last_flush: 0,
            last_prompt: None,
            paused: false,
            carry: Vec::new(),
        };
        session.write_meta()?;
        self.sessions.insert(terminal_id.to_string(), session);
        Ok(Some(id))
    }

    /// Feeds terminal output. Bytes that end in the middle of a character wait for the next call.
    pub fn output(&mut self, terminal_id: &str, bytes: &[u8]) -> io::Result<()> {
        let now = self.clock.monotonic_ms();
        let Some(session) = self.sessions.get_mut(terminal_id) else {
            return Ok(());
        };
        if session.paused {
            session.carry.clear();
            return Ok(());
        }
        if !self.enabled {
            return self.finish(terminal_id, None, now);
        }
        let text = decode_utf8(&mut session.carry, bytes);
        if text.is_empty() {
            return Ok(());
        }
        session.push_output(now, &text);
        self.after_write(terminal_id, now)
    }

    /// Records a terminal resize.
    pub fn resize(&mut self, terminal_id: &str, cols: u32, rows: u32) -> io::Result<()> {
        let now = self.clock.monotonic_ms();
        let Some(session) = self.sessions.get_mut(terminal_id) else {
            return Ok(());
        };
        session.append(now, 'r', &resize_data(cols, rows));
        self.after_write(terminal_id, now)
    }

    /// Notes that the user pressed Enter in an agent tab. Plain shells get no markers, and typed text is never stored.
    pub fn input(&mut self, terminal_id: &str, data: &str) -> io::Result<()> {
        let now = self.clock.monotonic_ms();
        let Some(session) = self.sessions.get_mut(terminal_id) else {
            return Ok(());
        };
        if session.paused || session.meta.agent == "shell" || !data.contains('\r') {
            return Ok(());
        }
        let at = session.elapsed(now);
        if session
            .last_prompt
            .is_some_and(|last| at.saturating_sub(last) < PROMPT_GAP_MS)
        {
            return Ok(());
        }
        session.last_prompt = Some(at);
        self.marker(terminal_id, Marker::Prompt)
    }

    /// Adds a marker event at the current time.
    pub fn marker(&mut self, terminal_id: &str, kind: Marker) -> io::Result<()> {
        let now = self.clock.monotonic_ms();
        let Some(session) = self.sessions.get_mut(terminal_id) else {
            return Ok(());
        };
        session.append(now, 'm', kind.as_str());
        self.after_write(terminal_id, now)
    }

    /// Pauses or resumes a recording. Output and prompts are dropped while paused. `None` when not recording.
    pub fn set_paused(&mut self, terminal_id: &str, paused: bool) -> io::Result<Option<bool>> {
        let now = self.clock.monotonic_ms();
        let Some(session) = self.sessions.get_mut(terminal_id) else {
            return Ok(None);
        };
        if session.paused != paused {
            if paused {
                session.append(now, 'm', Marker::Paused.as_str());
                session.paused = true;
            } else {
                session.paused = false;
                session.append(now, 'm', Marker::Resumed.as_str());
            }
            self.after_write(terminal_id, now)?;
        }
        Ok(Some(paused))
    }

    /// Renames a recording in its sidecar. Blank titles are ignored and titles are capped at 200 characters.
    pub fn set_title(&mut self, terminal_id: &str, title: &str) -> io::Result<()> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let Some(session) = self.sessions.get_mut(terminal_id) else {
            return Ok(());
        };
        session.meta.title = trimmed.chars().take(MAX_TITLE_CHARS).collect();
        session.write_meta()
    }

    /// Ends the terminal's recording. A given exit code adds an exit marker.
    pub fn stop(&mut self, terminal_id: &str, exit_code: Option<i64>) -> io::Result<()> {
        let now = self.clock.monotonic_ms();
        self.finish(terminal_id, exit_code, now)
    }

    /// Ends every open recording.
    pub fn close_all(&mut self) -> io::Result<()> {
        let ids: Vec<String> = self.sessions.keys().cloned().collect();
        let results = ids.iter().map(|id| self.stop(id, None)).collect();
        first_error(results)
    }

    /// Writes everything buffered so far. Call this from the supervisor's timer so idle output reaches disk.
    pub fn flush(&mut self) -> io::Result<()> {
        let now = self.clock.monotonic_ms();
        let ids: Vec<String> = self.sessions.keys().cloned().collect();
        let results = ids.iter().map(|id| self.flush_one(id, now)).collect();
        first_error(results)
    }

    fn after_write(&mut self, terminal_id: &str, now: i64) -> io::Result<()> {
        let due = self.sessions.get(terminal_id).is_some_and(|s| s.due(now));
        if due {
            self.flush_one(terminal_id, now)
        } else {
            Ok(())
        }
    }

    fn flush_one(&mut self, terminal_id: &str, now: i64) -> io::Result<()> {
        let Some(session) = self.sessions.get_mut(terminal_id) else {
            return Ok(());
        };
        if session.flush(now)? {
            self.finish(terminal_id, None, now)
        } else {
            Ok(())
        }
    }

    fn finish(&mut self, terminal_id: &str, exit_code: Option<i64>, now: i64) -> io::Result<()> {
        let Some(mut session) = self.sessions.remove(terminal_id) else {
            return Ok(());
        };
        if exit_code.is_some() {
            session.append(now, 'm', Marker::Exit.as_str());
        }
        session.meta.ended_at = Some(self.clock.wall_ms());
        session.meta.exit_code = exit_code;
        let flushed = session.flush(now).map(|_| ());
        let saved = session.write_meta();
        flushed.and(saved)
    }
}
