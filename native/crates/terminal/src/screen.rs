//! A terminal screen that wraps alacritty_terminal and returns plain lines, the cursor and dawsha-core snapshots.

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::Config;
use alacritty_terminal::vte::ansi::Processor;
use alacritty_terminal::Term;

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use std::sync::{Arc, Mutex};

/// Collects what the terminal wants to write back to the program, such as the answer to a cursor
/// position query. Windows' console host waits for that answer before it sends any output.
#[derive(Clone, Default)]
pub struct Replies(Arc<Mutex<Vec<u8>>>);

impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(text) = event {
            if let Ok(mut out) = self.0.lock() {
                out.extend_from_slice(text.as_bytes());
            }
        }
    }
}

pub struct Screen {
    term: Term<Replies>,
    replies: Replies,
    parser: Processor,
}

impl Screen {
    /// Creates a new screen with the given columns and rows.
    pub fn new(cols: u16, rows: u16) -> Self {
        let replies = Replies::default();
        let term = Term::new(
            Config::default(),
            &TermSize::new(usize::from(cols), usize::from(rows)),
            replies.clone(),
        );
        let parser = Processor::new();
        Self {
            term,
            replies,
            parser,
        }
    }

    /// Feeds bytes into the terminal's processor.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    /// Resizes the terminal to the given columns and rows.
    /// Takes the bytes the terminal produced in reply to the program (cursor reports, device
    /// attributes); the caller must write them to the program's input.
    pub fn take_replies(&mut self) -> Vec<u8> {
        self.replies
            .0
            .lock()
            .map(|mut out| std::mem::take(&mut *out))
            .unwrap_or_default()
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.term
            .resize(TermSize::new(cols as usize, rows as usize));
    }

    /// Returns the current dimensions of the screen.
    pub fn size(&self) -> (u16, u16) {
        let cols = u16::try_from(self.term.columns()).unwrap_or(u16::MAX);
        let rows = u16::try_from(self.term.screen_lines()).unwrap_or(u16::MAX);
        (cols, rows)
    }

    /// Returns the plain text lines of the screen, trimmed and filtered.
    pub fn lines(&self) -> Vec<String> {
        let (_, rows) = self.size();
        let mut result = Vec::with_capacity(rows as usize);
        for y in 0..rows as usize {
            result.push(self.row_text(y));
        }
        while result.last().is_some_and(String::is_empty) {
            result.pop();
        }
        result
    }

    /// Scrolls the view into the history: positive `lines` go back (up), negative come forward.
    pub fn scroll(&mut self, lines: i32) {
        self.term.scroll_display(Scroll::Delta(lines));
    }

    /// Returns to the live screen (the bottom of the history).
    pub fn scroll_to_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }

    /// How many lines the view is scrolled back; 0 is the live screen.
    pub fn display_offset(&self) -> usize {
        self.term.grid().display_offset()
    }

    fn offset(&self) -> i32 {
        i32::try_from(self.display_offset()).unwrap_or(i32::MAX)
    }

    /// Returns the current cursor position.
    pub fn cursor(&self) -> Cursor {
        let point = self.term.grid().cursor.point;
        let (_, rows) = self.size();
        // While scrolled back the cursor's row moves down with the view; it is kept on the screen.
        let row = (point.line.0 + self.offset()).clamp(0, i32::from(rows.max(1)) - 1);
        Cursor {
            row: u16::try_from(row).unwrap_or(0),
            col: u16::try_from(point.column.0).unwrap_or(u16::MAX),
        }
    }

    /// Returns a snapshot of the current screen state.
    pub fn snapshot(&self, session: SessionId, generation: u64, seq: u64) -> Snapshot {
        let (_, rows) = self.size();
        let mut lines = self.lines();
        while lines.len() < rows as usize {
            lines.push(String::new());
        }
        Snapshot {
            session,
            generation,
            seq,
            cols: self.size().0,
            rows,
            lines,
            cursor: self.cursor(),
        }
    }

    fn row_text(&self, y: usize) -> String {
        let (cols, _) = self.size();
        let mut s = String::new();
        for x in 0..cols as usize {
            let line = Line(i32::try_from(y).unwrap_or(i32::MAX) - self.offset());
            let cell = &self.term.grid()[line][Column(x)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            s.push(cell.c);
            if let Some(chars) = cell.zerowidth() {
                for c in chars {
                    s.push(*c);
                }
            }
        }
        s.trim_end_matches(' ').to_string()
    }
}
