//! A terminal screen that wraps alacritty_terminal and returns plain lines, the cursor and dawsha-core snapshots.

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use alacritty_terminal::Term;

use crate::osc::{OscEvent, OscParser};
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::vte::ansi::{Color as TermColor, NamedColor};
use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, LinkRun, Snapshot};
use dawsha_core::style::{
    runs_from_looks, Color, Look, Run, BOLD, DIM, INVERSE, ITALIC, STRIKE, UNDERLINE,
};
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
    osc: OscParser,
    osc_events: Vec<OscEvent>,
}

impl Screen {
    /// Creates a new screen with the given columns and rows.
    pub fn new(cols: u16, rows: u16) -> Self {
        Self::new_with_secret(cols, rows, None)
    }

    /// Creates a screen whose command completion events must carry the supplied session secret.
    pub fn new_with_secret(cols: u16, rows: u16, secret: Option<&str>) -> Self {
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
            osc: secret.map_or_else(OscParser::default, OscParser::with_secret),
            osc_events: Vec::new(),
        }
    }

    /// Feeds bytes into the terminal's processor.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.osc_events.extend(self.osc.feed(bytes));
        self.parser.advance(&mut self.term, bytes);
    }

    /// Takes terminal events collected from the same PTY bytes as the screen.
    pub fn take_osc_events(&mut self) -> Vec<OscEvent> {
        std::mem::take(&mut self.osc_events)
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

    /// Whether the program asked for pasted text to be bracketed.
    pub fn bracketed_paste(&self) -> bool {
        self.term.mode().contains(TermMode::BRACKETED_PASTE)
    }

    /// The last `count` lines of the history and the screen together, ignoring where the view is scrolled to.
    pub fn tail(&self, count: usize) -> String {
        let (_, rows) = self.size();
        let history = i32::try_from(self.term.grid().history_size()).unwrap_or(i32::MAX);
        let mut lines: Vec<String> = (-history..i32::from(rows))
            .map(|line| self.cells(Line(line)).0.trim_end_matches(' ').to_string())
            .collect();
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines
            .split_off(lines.len().saturating_sub(count))
            .join("\n")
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
        let mut styles = self.styles();
        styles.resize(usize::from(rows), Vec::new());
        Snapshot {
            session,
            generation,
            seq,
            cols: self.size().0,
            rows,
            lines,
            styles,
            cursor: self.cursor(),
        }
    }

    fn row_text(&self, y: usize) -> String {
        self.row(y).0.trim_end_matches(' ').to_string()
    }

    /// One row's characters and the look of each one, wide-character spacers skipped and
    /// combining marks kept (each mark takes its base character's look).
    fn row(&self, y: usize) -> (String, Vec<Look>) {
        self.cells(Line(i32::try_from(y).unwrap_or(i32::MAX) - self.offset()))
    }

    fn cells(&self, line: Line) -> (String, Vec<Look>) {
        let (cols, _) = self.size();
        let mut text = String::new();
        let mut looks = Vec::with_capacity(usize::from(cols));
        for x in 0..usize::from(cols) {
            let cell = &self.term.grid()[line][Column(x)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            let look = look_of(cell);
            text.push(cell.c);
            looks.push(look);
            for c in cell.zerowidth().into_iter().flatten() {
                text.push(*c);
                looks.push(look);
            }
        }
        (text, looks)
    }

    /// The style runs of every row on screen (as many rows as [`Screen::lines`] returns).
    pub fn styles(&self) -> Vec<Vec<Run>> {
        let count = self.lines().len();
        (0..count)
            .map(|y| runs_from_looks(&self.row(y).1))
            .collect()
    }
}

/// The longest hyperlink address kept, and the most link runs one screen reports.
const LINK_BYTES: usize = 2048;
const LINK_RUNS: usize = 512;

impl Screen {
    /// The hyperlinks (OSC 8) on screen, as runs of characters of [`Screen::lines`].
    pub fn links(&self) -> Vec<LinkRun> {
        let (cols, rows) = self.size();
        let mut runs: Vec<LinkRun> = Vec::new();
        for y in 0..rows {
            let line = Line(i32::from(y) - self.offset());
            let mut at: u16 = 0;
            for x in 0..usize::from(cols) {
                let cell = &self.term.grid()[line][Column(x)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                let marks = cell.zerowidth().map_or(0, <[char]>::len);
                let width = u16::try_from(marks + 1).unwrap_or(1);
                if let Some(link) = cell.hyperlink() {
                    let url = link.uri();
                    let room = runs.len() < LINK_RUNS;
                    match runs.last_mut() {
                        Some(run) if run.row == y && run.col + run.len == at && run.url == url => {
                            run.len = run.len.saturating_add(width);
                        }
                        _ if room && url.len() <= LINK_BYTES => {
                            runs.push(LinkRun {
                                row: y,
                                col: at,
                                len: width,
                                url: url.to_string(),
                            });
                        }
                        _ => {}
                    }
                }
                at = at.saturating_add(width);
            }
        }
        runs
    }
}

/// How a cell looks, in the protocol's terms.
fn look_of(cell: &Cell) -> Look {
    let pairs = [
        (Flags::BOLD, BOLD),
        (Flags::ITALIC, ITALIC),
        (Flags::ALL_UNDERLINES, UNDERLINE),
        (Flags::INVERSE, INVERSE),
        (Flags::DIM, DIM),
        (Flags::STRIKEOUT, STRIKE),
    ];
    let flags = pairs
        .iter()
        .filter(|(f, _)| cell.flags.intersects(*f))
        .fold(0, |acc, (_, bit)| acc | bit);
    Look {
        fg: color_of(cell.fg),
        bg: color_of(cell.bg),
        flags,
    }
}

fn color_of(color: TermColor) -> Color {
    match color {
        TermColor::Spec(rgb) => Color::Rgb(rgb.r, rgb.g, rgb.b),
        TermColor::Indexed(i) => Color::Indexed(i),
        TermColor::Named(named) => named_index(named).map_or(Color::Default, Color::Indexed),
    }
}

/// The palette index of a named colour; the dim variants use their normal colour (the DIM flag
/// carries the dimming). Foreground, background and cursor are the theme's defaults.
fn named_index(named: NamedColor) -> Option<u8> {
    use NamedColor::*;
    let index = match named {
        Black | DimBlack => 0,
        Red | DimRed => 1,
        Green | DimGreen => 2,
        Yellow | DimYellow => 3,
        Blue | DimBlue => 4,
        Magenta | DimMagenta => 5,
        Cyan | DimCyan => 6,
        White | DimWhite => 7,
        BrightBlack => 8,
        BrightRed => 9,
        BrightGreen => 10,
        BrightYellow => 11,
        BrightBlue => 12,
        BrightMagenta => 13,
        BrightCyan => 14,
        BrightWhite => 15,
        Foreground | Background | Cursor | BrightForeground | DimForeground => return None,
    };
    Some(index)
}

/// Text to type into a program as one insertion, as Electron's `insertionData` builds it. Control characters go, so
/// nothing inside the text can end a paste; several lines are bracketed, or joined when the program did not ask for that.
pub fn insertion_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let clean: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    if !clean.contains('\n') {
        return clean.into_bytes();
    }
    if bracketed {
        return format!("\x1b[200~{}\x1b[201~", clean.replace('\n', "\r")).into_bytes();
    }
    // Joined into one line, a tab would ask a shell to complete.
    let spaced = clean.replace('\t', " ");
    let lines: Vec<&str> = spaced
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    lines.join(" ").into_bytes()
}
