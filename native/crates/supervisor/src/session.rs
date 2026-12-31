//! One running program in a pseudo-terminal, with the screen it draws and the changes since the last look.

use std::error::Error;
use std::fmt;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::echo::Echo;
use crate::pane_env::{CLAUDE_HOME_VAR, CLAUDE_LOGIN_VARS, INHERITED_SESSION_VARS};
use dawsha_core::{
    diff::diff_styled,
    ids::SessionId,
    snapshot::{Delta, Snapshot},
};
use dawsha_terminal::osc::OscEvent;
use dawsha_terminal::screen::Screen;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};

const MAX_QUEUED_OSC_EVENTS: usize = 128;
/// The console may still be passing on a program's last lines after it ended, so its session stays until
/// the output has been quiet this long.
const LAST_OUTPUT_QUIET: Duration = Duration::from_millis(300);
/// The longest an ended program's session waits for that quiet.
const LAST_OUTPUT_LIMIT: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub enum SessionError {
    Pty(String),
    Io(std::io::Error),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SessionError::Pty(s) => write!(f, "PTY error: {}", s),
            SessionError::Io(e) => write!(f, "IO error: {}", e),
        }
    }
}

impl Error for SessionError {}

impl From<std::io::Error> for SessionError {
    fn from(e: std::io::Error) -> Self {
        SessionError::Io(e)
    }
}

#[derive(Clone)]
pub struct SpawnSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

/// The environment's values are left out: one of them is the pane's secret.
impl fmt::Debug for SpawnSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.env.iter().map(|(name, _)| name.as_str()).collect();
        f.debug_struct("SpawnSpec")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("cwd", &self.cwd)
            .field("env", &names)
            .field("cols", &self.cols)
            .field("rows", &self.rows)
            .finish()
    }
}

pub struct Session {
    id: SessionId,
    screen: Screen,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    output: mpsc::Receiver<Vec<u8>>,
    echo: Arc<Echo>,
    last_lines: Vec<String>,
    last_styles: Vec<Vec<dawsha_core::style::Run>>,
    last_cursor: Option<dawsha_core::snapshot::Cursor>,
    /// The screen's revision when the rows above were read.
    last_revision: u64,
    seq: u64,
    exit: Option<Option<i32>>,
    ended_at: Option<Instant>,
    last_output: Instant,
    osc_events: Vec<OscEvent>,
    recording_pending: Vec<u8>,
    _script_folder: Option<crate::shell_integration::ScriptFolder>,
    last_links: Vec<dawsha_core::snapshot::LinkRun>,
    /// The mouse mode the window was last told.
    last_mouse: dawsha_core::message::MouseMode,
    resizing: Option<Resizing>,
    /// The size to ask for next. The console gets one at a time: what it draws for a size that already changed again
    /// fits no screen.
    next_size: Option<(u16, u16)>,
    /// A new size the window was not told yet.
    resized: Option<(u16, u16)>,
}

/// A size the console was given, while what it draws may still be for the old one.
struct Resizing {
    cols: u16,
    rows: u16,
    /// When the screen takes the size whatever the console sent.
    until: Instant,
}

/// How long the console's own repaint is waited for after a new size.
const REPAINT_WAIT: Duration = Duration::from_millis(150);

/// How many rows of `cols` cells the lines in `drawn` take, with those that wrap.
fn rows_taken(drawn: &[u8], cols: u16) -> usize {
    String::from_utf8_lossy(drawn)
        .split('\n')
        .map(|line| {
            let mut cells = 0;
            let mut escape = false;
            for c in line.chars() {
                match (escape, c) {
                    (false, '\u{1b}') => escape = true,
                    (true, _) => escape = !(c.is_ascii_alphabetic() || c == '~'),
                    (false, c) if c.is_control() => {}
                    (false, c) => cells += 1 + usize::from(dawsha_terminal::screen::is_wide(c)),
                }
            }
            usize::from(cells > 0) * (cells.saturating_sub(1) / usize::from(cols.max(1))) + 1
        })
        .sum()
}

/// Where in `chunk` the console starts to draw for its new size of `cols` and `rows`. `below` is how many rows the
/// screen still has under the cursor.
fn repaint_start(chunk: &[u8], (cols, rows): (u16, u16), below: usize) -> Option<usize> {
    let last = |mark: &[u8]| chunk.windows(mark.len()).rposition(|bytes| bytes == mark);
    // The first time, the console says the size.
    if let Some(at) = last(format!("\x1b[8;{rows};{cols}t").as_bytes()) {
        return Some(at);
    }
    let breaks = |from: usize| chunk[from..].iter().filter(|byte| **byte == b'\n').count();
    // Later it paints its whole screen from the top. A picture with more rows was drawn for a larger screen, and a
    // step to the top without rows after it only places the cursor.
    if let Some(at) = last(b"\x1b[H") {
        if breaks(at) > 0 && rows_taken(&chunk[at..], cols) <= usize::from(rows) {
            return Some(at);
        }
    }
    // More rows than there is room for: this is for the larger screen already.
    (usize::from(rows) > below && breaks(0) > below && breaks(0) < usize::from(rows)).then_some(0)
}

impl Session {
    pub fn spawn(id: SessionId, spec: &SpawnSpec) -> Result<Self, SessionError> {
        let secret = session_secret()?;
        let system = native_pty_system();
        let size = PtySize {
            rows: spec.rows,
            cols: spec.cols,
            pixel_width: 0,
            pixel_height: 0,
        };

        let pair = system
            .openpty(size)
            .map_err(|e| SessionError::Pty(e.to_string()))?;
        let mut builder = CommandBuilder::new(spec.program.clone());
        let integrated =
            crate::shell_integration::integrated_launch(&spec.program, &spec.args, &secret)
                .map_err(SessionError::Pty)?;
        let args = integrated
            .as_ref()
            .map_or(&spec.args, |launch| &launch.args);
        for arg in args {
            builder.arg(arg.clone());
        }
        for name in INHERITED_SESSION_VARS {
            builder.env_remove(name);
        }
        if spec.env.iter().any(|(name, _)| name == CLAUDE_HOME_VAR) {
            for name in CLAUDE_LOGIN_VARS {
                builder.env_remove(name);
            }
        }
        // Dawsha started from Apple's Terminal is not that terminal, whose shell scripts keep a history of their own.
        if cfg!(target_os = "macos") {
            builder.env_remove("TERM_PROGRAM");
        }
        // Agents read these to choose full colour.
        builder.env("TERM", "xterm-256color");
        builder.env("COLORTERM", "truecolor");
        for (key, val) in &spec.env {
            builder.env(key.clone(), val.clone());
        }
        if let Some(launch) = integrated.as_ref() {
            for (key, value) in &launch.env {
                builder.env(key.clone(), value.clone());
            }
        }
        if let Some(ref cwd) = spec.cwd {
            builder.cwd(cwd.clone());
        }

        let slave = pair.slave;
        let child = slave
            .spawn_command(builder)
            .map_err(|e| SessionError::Pty(e.to_string()))?;
        drop(slave);

        let master = pair.master;
        let mut reader = master
            .try_clone_reader()
            .map_err(|e| SessionError::Pty(e.to_string()))?;
        let writer = master
            .take_writer()
            .map_err(|e| SessionError::Pty(e.to_string()))?;

        let (tx, rx) = mpsc::channel();
        let echo = Arc::new(Echo::default());
        let heard = echo.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                        heard.printed(Instant::now());
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            id,
            screen: Screen::new_with_secret(spec.cols, spec.rows, Some(&secret)),
            master,
            writer,
            child,
            output: rx,
            echo,
            last_lines: Vec::new(),
            last_styles: Vec::new(),
            last_cursor: None,
            last_revision: 0,
            seq: 0,
            exit: None,
            ended_at: None,
            last_output: Instant::now(),
            osc_events: Vec::new(),
            recording_pending: Vec::new(),
            _script_folder: integrated.and_then(|launch| launch.folder),
            last_links: Vec::new(),
            last_mouse: dawsha_core::message::MouseMode::Off,
            resizing: None,
            next_size: None,
            resized: None,
        })
    }

    /// The process id of the program, or None when the platform does not report one.
    pub fn process_id(&self) -> Option<u32> {
        self.child.process_id()
    }

    pub fn id(&self) -> SessionId {
        self.id
    }

    /// Removes per-session shell startup files and reports any cleanup failure.
    pub fn cleanup_integration(&mut self) -> Result<(), String> {
        let Some(folder) = self._script_folder.take() else {
            return Ok(());
        };
        folder
            .remove()
            .map_err(|_| "The shell integration files could not be removed.".to_string())
    }

    /// The last `lines` lines of the history and the screen.
    pub fn tail(&self, lines: usize) -> String {
        self.screen.tail(lines)
    }

    /// The bytes still held back from the recording, for a session that is ending.
    pub fn take_held(&mut self) -> Vec<u8> {
        dawsha_terminal::osc::held_for_recording(std::mem::take(&mut self.recording_pending))
    }

    /// Scrolls the view back (positive) or forward (negative) through the history.
    pub fn scroll(&mut self, lines: i32) {
        self.screen.scroll(lines);
    }

    /// How many lines the view is scrolled back; 0 is live.
    pub fn display_offset(&self) -> usize {
        self.screen.display_offset()
    }

    /// Text as the bytes its program expects for one insertion.
    pub fn insertion(&self, text: &str) -> Vec<u8> {
        dawsha_terminal::screen::insertion_bytes(text, self.screen.bracketed_paste())
    }

    /// Clipboard text as the bytes its program expects for a paste.
    pub fn paste(&self, text: &str) -> Vec<u8> {
        dawsha_terminal::screen::paste_bytes(text, self.screen.bracketed_paste())
    }

    /// Sends typed input to the program; the view returns to the live screen first.
    pub fn type_input(&mut self, bytes: &[u8]) -> Result<(), SessionError> {
        self.screen.scroll_to_bottom();
        self.echo.typed(Instant::now());
        self.write_input(bytes)
    }

    pub fn write_input(&mut self, bytes: &[u8]) -> Result<(), SessionError> {
        self.writer.write_all(bytes)?;
        self.writer.flush()?;
        Ok(())
    }

    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), SessionError> {
        if let Some(new) = &self.resizing {
            self.next_size = Some((cols, rows)).filter(|size| *size != (new.cols, new.rows));
            return Ok(());
        }
        let size = PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        };
        self.master
            .resize(size)
            .map_err(|e| SessionError::Pty(e.to_string()))?;
        self.resizing = Some(Resizing {
            cols,
            rows,
            until: Instant::now() + REPAINT_WAIT,
        });
        if self.screen.size() == (cols, rows) {
            self.take_size();
        }
        Ok(())
    }

    /// Gives the screen the size the console already has.
    fn take_size(&mut self) {
        if let Some(Resizing { cols, rows, .. }) = self.resizing.take() {
            self.screen.resize(cols, rows);
            self.resized = Some((cols, rows));
        }
    }

    /// The size the screen has taken since the last call.
    pub fn take_resized(&mut self) -> Option<(u16, u16)> {
        self.resized.take()
    }

    /// Feeds the screen. What the console still drew for the old size goes to the screen while it has that size: on a
    /// smaller one its blank rows would push lines into the history that the repaint then shows again.
    fn feed(&mut self, chunk: &[u8]) {
        let start = self.resizing.as_ref().and_then(|new| {
            let row = usize::from(self.screen.cursor_row());
            let old = usize::from(self.screen.size().1);
            // Only a taller screen has rows the old one lacks.
            let below = if usize::from(new.rows) > old {
                old.saturating_sub(row + 1)
            } else {
                usize::MAX
            };
            repaint_start(chunk, (new.cols, new.rows), below)
        });
        let (before, repaint) = chunk.split_at(start.unwrap_or(chunk.len()));
        self.screen.feed(before);
        if start.is_some() {
            self.take_size();
            self.screen.feed(repaint);
        }
    }

    /// Calls `wake` when this session prints just after it was typed into, so the echo does not wait for the next tick.
    pub fn on_echo(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.echo.wake.set(Box::new(wake));
    }

    /// Feeds the output waiting on the pty into the screen and returns those bytes, so a recording gets
    /// exactly what the screen got.
    pub fn pump(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        while let Ok(chunk) = self.output.try_recv() {
            self.last_output = Instant::now();
            self.feed(&chunk);
            self.osc_events.extend(self.screen.take_osc_events());
            let overflow = self.osc_events.len().saturating_sub(MAX_QUEUED_OSC_EVENTS);
            if overflow > 0 {
                self.osc_events.drain(..overflow);
            }
            out.extend_from_slice(&chunk);
        }
        if self
            .resizing
            .as_ref()
            .is_some_and(|new| Instant::now() >= new.until)
        {
            self.take_size();
        }
        if self.resizing.is_none() {
            if let Some((cols, rows)) = self.next_size.take() {
                // An error means the program has exited; tick reports that.
                let _ = self.resize(cols, rows);
            }
        }
        let replies = self.screen.take_replies();
        if !replies.is_empty() {
            // A program that asked for the cursor position waits for this; a write error means it exited.
            let _ = self.write_input(&replies);
        }
        let mut combined = std::mem::take(&mut self.recording_pending);
        combined.extend_from_slice(&out);
        let (safe, pending) = dawsha_terminal::osc::strip_command_sequences_pending(&combined);
        self.recording_pending = pending;
        safe
    }

    /// The changes since the last delta or snapshot: rows whose text or style changed, and the
    /// cursor. None when nothing changed.
    pub fn take_delta(&mut self, generation: u64) -> Option<Delta> {
        // Reading every cell of every session on each tick costs, so an untouched screen is not read.
        let revision = self.screen.revision();
        if self.last_cursor.is_some() && revision == self.last_revision {
            return None;
        }
        self.last_revision = revision;
        let (lines, styles) = self.screen.lines_and_styles();
        let cursor = self.screen.cursor();
        let (rows, row_styles) =
            diff_styled((&self.last_lines, &self.last_styles), (&lines, &styles));
        if rows.is_empty() && self.last_cursor == Some(cursor) {
            return None;
        }
        self.seq = self.seq.wrapping_add(1);
        self.last_lines = lines;
        self.last_styles = styles;
        self.last_cursor = Some(cursor);
        Some(Delta {
            session: self.id,
            generation,
            seq: self.seq,
            rows,
            styles: row_styles,
            cursor,
        })
    }

    /// How much of the mouse the program reads now; the window counts as told.
    pub fn mouse_mode(&mut self) -> dawsha_core::message::MouseMode {
        self.last_mouse = self.screen.mouse_mode();
        self.last_mouse
    }

    /// The same, when it is not what the window was last told.
    pub fn take_mouse_mode(&mut self) -> Option<dawsha_core::message::MouseMode> {
        (self.screen.mouse_mode() != self.last_mouse).then(|| self.mouse_mode())
    }

    /// Tells the program about the mouse, if it asked for it.
    pub fn mouse(&mut self, input: &dawsha_core::message::MouseInput) -> Result<(), SessionError> {
        let bytes = self.screen.mouse_report(input);
        if bytes.is_empty() {
            return Ok(());
        }
        self.write_input(&bytes)
    }

    /// Makes the next [`Session::take_links`] report them even if unchanged.
    pub fn forget_links(&mut self) {
        self.last_links.clear();
    }

    /// The screen's hyperlinks when they differ from the ones last taken.
    pub fn take_links(&mut self) -> Option<Vec<dawsha_core::snapshot::LinkRun>> {
        let links = self.screen.links();
        (links != self.last_links).then(|| {
            self.last_links.clone_from(&links);
            links
        })
    }

    pub fn lines(&self) -> Vec<String> {
        self.screen.lines()
    }

    /// See [`Screen::set_images`].
    pub fn set_images(&mut self, cell_pixels: Option<(u16, u16)>) {
        self.screen.set_images(cell_pixels);
    }

    /// See [`Screen::set_colors`].
    pub fn set_colors(&mut self, colors: Option<(u32, u32)>) {
        self.screen.set_colors(colors);
    }

    pub fn take_new_pictures(&mut self) -> Vec<(u32, dawsha_core::message::Picture)> {
        self.screen.take_new_pictures()
    }

    pub fn pictures(&self) -> impl Iterator<Item = &(u32, dawsha_core::message::Picture)> {
        self.screen.pictures()
    }

    /// Has history stand in for blank rows under the text, as an agent's pane wants.
    pub fn fill_blank_rows(&mut self) {
        self.screen.fill_blank_rows();
    }

    pub fn clear_history(&mut self) {
        self.screen.clear_history();
    }

    pub fn history(&self) -> (Vec<dawsha_core::message::HistoryRow>, u32, u32) {
        self.screen.history()
    }

    /// Takes shell and terminal events found in PTY output.
    pub fn take_osc_events(&mut self) -> Vec<OscEvent> {
        std::mem::take(&mut self.osc_events)
    }

    /// The whole screen; later deltas are relative to it.
    pub fn snapshot(&mut self, generation: u64) -> Snapshot {
        let snapshot = self
            .screen
            .snapshot(self.id, generation, self.seq.wrapping_add(1));
        self.seq = snapshot.seq;
        self.last_links.clear();
        (self.last_lines, self.last_styles) = self.screen.lines_and_styles();
        self.last_revision = self.screen.revision();
        self.last_cursor = Some(snapshot.cursor);
        snapshot
    }

    pub fn exit_code(&mut self) -> Option<Option<i32>> {
        if let Some(val) = self.exit {
            return Some(val);
        }
        match self.child.try_wait() {
            Ok(Some(status)) => {
                let code = Some(i32::try_from(status.exit_code()).unwrap_or(i32::MAX));
                self.exit = Some(code);
                Some(code)
            }
            Ok(None) => None,
            Err(_) => {
                self.exit = Some(None);
                Some(None)
            }
        }
    }

    /// The exit code, once the program has ended and its last output has arrived.
    pub fn finished(&mut self) -> Option<Option<i32>> {
        let code = self.exit_code()?;
        let ended = *self.ended_at.get_or_insert_with(Instant::now);
        let quiet = self.last_output.max(ended).elapsed() >= LAST_OUTPUT_QUIET;
        (quiet || ended.elapsed() >= LAST_OUTPUT_LIMIT).then_some(code)
    }

    /// When the program was seen to have ended.
    pub fn ended_at(&self) -> Option<SystemTime> {
        SystemTime::now().checked_sub(self.ended_at?.elapsed())
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

fn session_secret() -> Result<String, SessionError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| SessionError::Pty("Could not prepare shell integration.".into()))?;
    let mut secret = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        if write!(&mut secret, "{byte:02x}").is_err() {
            return Err(SessionError::Pty(
                "Could not prepare shell integration.".into(),
            ));
        }
    }
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::repaint_start;

    #[test]
    fn only_what_is_drawn_for_the_new_size_starts_it() {
        let old = b"\x1b[?25l\x1b[Hone\x1b[K\r\n\x1b[K\r\n\x1b[K\r\n\x1b[K";
        let new = b"\x1b[?25l\x1b[Hone\x1b[K\r\n\x1b[K";
        let start = |chunk: &[u8], rows| repaint_start(chunk, (80, rows), usize::MAX);
        assert_eq!(start(old, 2), None);
        assert_eq!(start(b"\r\nplain output", 2), None);
        assert_eq!(
            start(&[old.as_slice(), new].concat(), 2),
            Some(old.len() + 6)
        );
        // The first repaint says its size and ends with the cursor at the top.
        let first = b"\x1b[?25l\x1b[8;4;80t\x1b[K\r\n\x1b[K\r\n\x1b[K\r\n\x1b[K\x1b[H";
        assert_eq!(start(first, 4), Some(6));
        // As many rows, but a line of the wider screen does not fit in one.
        let wide = format!("\x1b[H\x1b[32m{}\x1b[K\r\n\x1b[K", "x".repeat(81));
        assert_eq!(start(wide.as_bytes(), 2), None);
        assert_eq!(repaint_start(wide.as_bytes(), (81, 2), usize::MAX), Some(0));
        // A blank taller screen, drawn from where the cursor is.
        let taller = b"\x1b[K\r\n\x1b[K\r\n\x1b[K\r\n\x1b[K\x1b[H";
        assert_eq!(repaint_start(taller, (80, 4), 1), Some(0));
    }
}
