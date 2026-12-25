//! A terminal screen that wraps alacritty_terminal and returns plain lines, the cursor and dawsha-core snapshots.

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, GridCell, Scroll};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::vte::ansi::{Handler, Processor};
use alacritty_terminal::Term;

use crate::images::{place, Cells, Scanner};
use crate::osc::{OscEvent, OscParser};
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::vte::ansi::{Color as TermColor, NamedColor, Rgb};
use dawsha_core::ids::SessionId;
use dawsha_core::message::{HistoryRow, Picture, HISTORY_ROW_LIMIT};
use dawsha_core::snapshot::{Cursor, LinkRun, Snapshot};
use dawsha_core::style::{
    runs_from_looks, Color, Look, Run, BOLD, DIM, INVERSE, ITALIC, STRIKE, UNDERLINE,
};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Collects what the terminal wants to write back to the program, such as the answer to a cursor
/// position query. Windows' console host waits for that answer before it sends any output.
#[derive(Clone, Default)]
pub struct Replies {
    out: Arc<Mutex<Vec<u8>>>,
    /// Text and ground as 0xRRGGBB, once a window has said them.
    colors: Arc<Mutex<Option<(u32, u32)>>>,
}

impl Replies {
    fn color(&self, index: usize) -> Option<Rgb> {
        let (text, ground) = (*self.colors.lock().ok()?)?;
        let value = if index == NamedColor::Background as usize {
            ground
        } else if index == NamedColor::Foreground as usize || index == NamedColor::Cursor as usize {
            text
        } else {
            return None;
        };
        let [_, r, g, b] = value.to_be_bytes();
        Some(Rgb { r, g, b })
    }
}

impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        let text = match event {
            Event::PtyWrite(text) => text,
            // Agents ask for the ground at start, to pick their own colours, and wait for the answer.
            Event::ColorRequest(index, words) => match self.color(index) {
                Some(color) => words(color),
                None => return,
            },
            _ => return,
        };
        if let Ok(mut out) = self.out.lock() {
            out.extend_from_slice(text.as_bytes());
        }
    }
}

pub struct Screen {
    term: Term<Replies>,
    replies: Replies,
    parser: Processor,
    osc: OscParser,
    osc_events: Vec<OscEvent>,
    scanner: Scanner,
    /// The cell size in pixels while a window wants images; None drops them.
    cell_pixels: Option<(u16, u16)>,
    pictures: VecDeque<(u32, Picture)>,
    new_pictures: Vec<u32>,
    next_picture: u32,
    /// When rows were written: (row counted from the oldest history row, Unix milliseconds), rows ascending.
    stamps: Vec<(usize, u64)>,
    /// Whether history stands in for the blank rows under an agent's drawing.
    fill: bool,
    /// Goes up with every call that can change what the rows or the cursor read as.
    revision: u64,
}

/// The scheme of the link runs that mark an image's cells: `dawsha-image:<id>:<image row>:<first column>`.
pub const IMAGE_SCHEME: &str = "dawsha-image:";
/// What one pane keeps of the images it was sent.
const PICTURE_BYTES: usize = 32 * 1024 * 1024;
const PICTURE_COUNT: usize = 64;
const IMAGE_CELLS_PER_READ: usize = 100_000;
const STAMP_GAP_MS: u64 = 400;
const MOST_STAMPS: usize = 3000;
/// alacritty's default history; once it is full, rows move without the count saying so.
const SCROLLBACK: usize = 10_000;
const HISTORY_BYTES: usize = 3 * 1024 * 1024;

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
            scanner: Scanner::default(),
            cell_pixels: None,
            pictures: VecDeque::new(),
            new_pictures: Vec::new(),
            next_picture: 0,
            stamps: Vec::new(),
            fill: false,
            revision: 0,
        }
    }

    /// Shows older lines above in place of blank rows under the text, so the last line sits at the bottom. For an
    /// agent, which redraws in place and can leave most of the screen empty; a shell's `clear` keeps its prompt at
    /// the top.
    pub fn fill_blank_rows(&mut self) {
        self.fill = true;
        self.touch();
    }

    /// The same number as before means the rows, their looks and the cursor read the same as before.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// Feeds bytes into the terminal's processor.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.touch();
        self.osc_events.extend(self.osc.feed(bytes));
        let mut from = 0;
        // A few bytes can ask for thousands of cells, so one read writes only so many.
        let mut room = IMAGE_CELLS_PER_READ;
        if let Some((width, height)) = self.cell_pixels {
            for (end, raw) in self.scanner.feed(bytes) {
                self.parser
                    .advance(&mut self.term, bytes.get(from..end).unwrap_or_default());
                from = end;
                let (cols, rows) = self.size();
                let cells = Cells {
                    width,
                    height,
                    cols,
                    rows,
                };
                if let Some(picture) = place(raw, cells) {
                    room = room.saturating_sub(self.show(picture, cells, room));
                }
            }
        }
        self.parser
            .advance(&mut self.term, bytes.get(from..).unwrap_or_default());
        self.stamp();
    }

    /// What the terminal answers a program that asks for its text and ground colours, as 0xRRGGBB.
    pub fn set_colors(&mut self, colors: Option<(u32, u32)>) {
        if let Ok(mut kept) = self.replies.colors.lock() {
            *kept = colors;
        }
    }

    /// Turns images on, with the size of a cell, or off; turned off, the kept images go.
    pub fn set_images(&mut self, cell_pixels: Option<(u16, u16)>) {
        self.cell_pixels = cell_pixels.filter(|(w, h)| *w > 0 && *h > 0);
        if self.cell_pixels.is_none() {
            self.scanner = Scanner::default();
            self.pictures.clear();
            self.new_pictures.clear();
        }
    }

    /// Writes the cells an image covers as linked blanks, so it scrolls, clears and rewraps with them, and leaves
    /// the cursor under it.
    fn show(&mut self, picture: Picture, cells: Cells, budget: usize) -> usize {
        let col = self.term.grid().cursor.point.column.0;
        let room = usize::from(cells.cols).saturating_sub(col);
        let wide = usize::from(picture.width.div_ceil(cells.width)).min(room);
        let tall = usize::from(picture.height.div_ceil(cells.height));
        if wide == 0 || tall == 0 || wide * tall > budget {
            return 0;
        }
        let id = self.next_picture;
        self.next_picture = self.next_picture.wrapping_add(1);
        let back = if col > 0 {
            format!("\r\n\x1b[{col}C")
        } else {
            "\r\n".into()
        };
        let blank = " ".repeat(wide);
        let mut out = String::new();
        for row in 0..tall {
            out.push_str(&format!(
                "\x1b]8;;{IMAGE_SCHEME}{id}:{row}:{col}\x1b\\{blank}\x1b]8;;\x1b\\{back}"
            ));
        }
        self.parser.advance(&mut self.term, out.as_bytes());
        self.pictures.push_back((id, picture));
        self.new_pictures.push(id);
        let mut bytes: usize = self.pictures.iter().map(|(_, p)| p.data.len()).sum();
        while self.pictures.len() > PICTURE_COUNT || bytes > PICTURE_BYTES {
            let Some((_, old)) = self.pictures.pop_front() else {
                break;
            };
            bytes -= old.data.len();
        }
        wide * tall
    }

    /// The images that arrived since the last call.
    pub fn take_new_pictures(&mut self) -> Vec<(u32, Picture)> {
        let new = std::mem::take(&mut self.new_pictures);
        self.pictures
            .iter()
            .filter(|(id, _)| new.contains(id))
            .cloned()
            .collect()
    }

    /// Every image still kept, for a window that just connected.
    pub fn pictures(&self) -> impl Iterator<Item = &(u32, Picture)> {
        self.pictures.iter()
    }

    fn stamp(&mut self) {
        let history = self.term.grid().history_size();
        if history >= SCROLLBACK || self.term.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        if self
            .stamps
            .last()
            .is_some_and(|(_, at)| now.saturating_sub(*at) < STAMP_GAP_MS)
        {
            return;
        }
        let row = history
            + usize::try_from(self.term.grid().cursor.point.line.0.max(0)).unwrap_or_default();
        while self.stamps.last().is_some_and(|(at, _)| *at >= row) {
            self.stamps.pop();
        }
        self.stamps.push((row, now));
        if self.stamps.len() > MOST_STAMPS {
            self.stamps.drain(..self.stamps.len() - MOST_STAMPS);
        }
    }

    /// The newest rows of the history and the screen with their looks, the row that is the top of the live screen,
    /// and how far the view is scrolled back.
    pub fn history(&self) -> (Vec<HistoryRow>, u32, u32) {
        // A full-screen program has no history to read.
        if self.term.mode().contains(TermMode::ALT_SCREEN) {
            return (Vec::new(), 0, 0);
        }
        let (_, screen) = self.size();
        let history = self.term.grid().history_size();
        let newest = i32::from(screen);
        let oldest = -i32::try_from(history).unwrap_or(i32::MAX);
        let last_column = Column(self.term.columns().saturating_sub(1));
        let mut rows = Vec::new();
        let mut bytes = 0;
        for line in (oldest..newest).rev() {
            let (text, looks) = self.cells(Line(line));
            let wrapped = line > oldest
                && self.term.grid()[Line(line - 1)][last_column]
                    .flags
                    .contains(Flags::WRAPLINE);
            let text = text.trim_end_matches(' ').to_string();
            let runs = runs_from_looks(&looks);
            bytes += text.len() + runs.len() * 11 + 16;
            if rows.len() == HISTORY_ROW_LIMIT || bytes > HISTORY_BYTES {
                break;
            }
            let absolute = usize::try_from(line - oldest).unwrap_or_default();
            let stamp = self.stamps.partition_point(|(row, _)| *row < absolute);
            rows.push(HistoryRow {
                text,
                runs,
                wrapped,
                at: self.stamps.get(stamp).map_or(0, |(_, at)| *at),
            });
        }
        rows.reverse();
        let mut top = rows.len().saturating_sub(usize::from(screen));
        // At the bottom the view starts above the live screen by the rows filled from history.
        if self.display_offset() == 0 {
            top = top.saturating_sub(self.floor());
        }
        while rows.len() > top + 1 && rows.last().is_some_and(|row| row.text.is_empty()) {
            rows.pop();
        }
        (
            rows,
            u32::try_from(top).unwrap_or(u32::MAX),
            u32::try_from(self.display_offset()).unwrap_or(u32::MAX),
        )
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
            .out
            .lock()
            .map(|mut out| std::mem::take(&mut *out))
            .unwrap_or_default()
    }

    /// Changes the size. The Windows console keeps the line at the top of its screen where it is when it can, and
    /// then repaints its screen from the top. The same line has to be at the top here, or the repaint covers lines
    /// that are nowhere else, or shows lines a second time that are already in the history.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.touch();
        let top = self.top_line();
        let size = |rows: usize| TermSize::new(usize::from(cols), rows);
        let rows = usize::from(rows);
        self.term.resize(size(rows));
        let Some(top) = top else {
            return;
        };
        let at = self.row_of(top);
        if at > 0 {
            let above = usize::try_from(at).unwrap_or_default();
            Handler::scroll_up(&mut self.term, above);
            Handler::move_up(&mut self.term, above);
        } else if at < 0 {
            let hidden = usize::try_from(-at).unwrap_or_default();
            let back = hidden.min(self.blank_below());
            // Growing brings the rows back, and shrinking then takes the blank ones at the end.
            self.term.resize(size(rows + back));
            self.term.resize(size(rows));
        }
    }

    /// Whether the text in `line` goes on in the row under it.
    fn wraps(&self, line: i32) -> bool {
        let grid = self.term.grid();
        line >= grid.topmost_line().0
            && grid[Line(line)][grid.last_column()]
                .flags
                .contains(Flags::WRAPLINE)
    }

    /// The first row of the text that `line` is a part of.
    fn start_of(&self, line: i32) -> i32 {
        let mut line = line;
        while self.wraps(line - 1) {
            line -= 1;
        }
        line
    }

    /// Where the top of the screen is in the text: how many whole lines above the cursor's, and how many cells into
    /// its own line. None for a full-screen program, which has no history.
    fn top_line(&self) -> Option<(usize, usize)> {
        if self.term.mode().contains(TermMode::ALT_SCREEN) {
            return None;
        }
        let grid = self.term.grid();
        let start = self.start_of(0);
        let mut line = self.start_of(grid.cursor.point.line.0);
        let mut above = 0;
        while line > start {
            line = self.start_of(line - 1);
            above += 1;
        }
        let rows = usize::try_from(-start).unwrap_or_default();
        Some((above, rows * grid.columns()))
    }

    /// The row where that place is now; negative in the history.
    fn row_of(&self, (above, cells): (usize, usize)) -> i32 {
        let grid = self.term.grid();
        let cursor = grid.cursor.point.line.0;
        let mut line = self.start_of(cursor);
        for _ in 0..above {
            if line <= grid.topmost_line().0 {
                break;
            }
            line = self.start_of(line - 1);
        }
        // Part of a line may be only in the history: its row stays there whole.
        let into = i32::try_from(cells.div_ceil(grid.columns().max(1))).unwrap_or(i32::MAX);
        line.saturating_add(into).min(cursor)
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

    /// How much of the mouse the program reads now.
    pub fn mouse_mode(&self) -> dawsha_core::message::MouseMode {
        crate::mouse::mode_of(*self.term.mode())
    }

    /// The bytes that tell the program about `input`; empty when it did not ask for it.
    pub fn mouse_report(&self, input: &dawsha_core::message::MouseInput) -> Vec<u8> {
        // The program knows its own screen, which starts under the rows filled from history.
        let filled = u16::try_from(self.floor()).unwrap_or(u16::MAX);
        let Some(row) = input.row.checked_sub(filled) else {
            return Vec::new();
        };
        let input = dawsha_core::message::MouseInput { row, ..*input };
        crate::mouse::report(*self.term.mode(), &input)
    }

    /// The last `count` lines of the history and the screen together, ignoring where the view is scrolled to.
    pub fn tail(&self, count: usize) -> String {
        let (_, rows) = self.size();
        let history = i32::try_from(self.term.grid().history_size()).unwrap_or(i32::MAX);
        let mut lines: Vec<String> = (-history..i32::from(rows))
            .rev()
            .map(|line| self.cells(Line(line)).0.trim_end_matches(' ').to_string())
            .skip_while(String::is_empty)
            .take(count)
            .collect();
        lines.reverse();
        lines.join("\n")
    }

    /// Drops the lines that scrolled off; the screen itself stays.
    pub fn clear_history(&mut self) {
        self.touch();
        self.term.scroll_display(Scroll::Bottom);
        let gone = self.term.grid().history_size();
        self.stamps.retain(|(row, _)| *row >= gone);
        for (row, _) in &mut self.stamps {
            *row -= gone;
        }
        self.term.grid_mut().clear_history();
    }

    /// Scrolls the view into the history: positive `lines` go back (up), negative come forward.
    pub fn scroll(&mut self, lines: i32) {
        self.touch();
        let floor = i32::try_from(self.floor()).unwrap_or(i32::MAX);
        let from = self.offset();
        let to = from.saturating_add(lines).max(0);
        // Back at the filled rows is back at the live screen.
        let to = if to <= floor { 0 } else { to };
        let now = i32::try_from(self.display_offset()).unwrap_or(i32::MAX);
        self.term
            .scroll_display(Scroll::Delta(to.saturating_sub(now)));
    }

    /// Returns to the live screen (the bottom of the history).
    pub fn scroll_to_bottom(&mut self) {
        self.touch();
        self.term.scroll_display(Scroll::Bottom);
    }

    /// How many lines the view is scrolled back; 0 is the live screen.
    pub fn display_offset(&self) -> usize {
        self.term.grid().display_offset()
    }

    /// How many rows of history the view shows: what was scrolled to, and never less than [`Screen::floor`].
    fn offset(&self) -> i32 {
        i32::try_from(self.display_offset().max(self.floor())).unwrap_or(i32::MAX)
    }

    /// The blank rows under the text and the cursor that history can stand in for.
    fn floor(&self) -> usize {
        if !self.fill || self.term.mode().contains(TermMode::ALT_SCREEN) {
            return 0;
        }
        self.blank_below().min(self.term.grid().history_size())
    }

    /// The blank rows at the end of the screen, under the cursor.
    fn blank_below(&self) -> usize {
        let grid = self.term.grid();
        let cursor = usize::try_from(grid.cursor.point.line.0).unwrap_or_default();
        let blank = |line: &usize| {
            let row = &grid[Line(i32::try_from(*line).unwrap_or(i32::MAX))];
            (0..grid.columns()).all(|x| row[Column(x)].is_empty())
        };
        (cursor + 1..grid.screen_lines())
            .rev()
            .take_while(blank)
            .count()
    }

    /// The cursor's row on the program's own screen, wherever the view is.
    pub fn cursor_row(&self) -> u16 {
        u16::try_from(self.term.grid().cursor.point.line.0).unwrap_or(0)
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
        let (mut lines, mut styles) = self.lines_and_styles();
        lines.resize(usize::from(rows), String::new());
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
        self.lines_and_styles().1
    }

    /// [`Screen::lines`] and [`Screen::styles`] in one walk over the cells.
    pub fn lines_and_styles(&self) -> (Vec<String>, Vec<Vec<Run>>) {
        let (_, rows) = self.size();
        let (mut lines, mut styles): (Vec<String>, Vec<Vec<Run>>) = (0..usize::from(rows))
            .map(|y| {
                let (mut text, looks) = self.row(y);
                text.truncate(text.trim_end_matches(' ').len());
                (text, runs_from_looks(&looks))
            })
            .unzip();
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
            styles.pop();
        }
        (lines, styles)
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
                // An image is placed by cell, not by character.
                let image = cell
                    .hyperlink()
                    .is_some_and(|link| link.uri().starts_with(IMAGE_SCHEME));
                let start = if image {
                    u16::try_from(x).unwrap_or(u16::MAX)
                } else {
                    at
                };
                let marks = cell.zerowidth().map_or(0, <[char]>::len);
                let width = u16::try_from(marks + 1).unwrap_or(1);
                if let Some(link) = cell.hyperlink() {
                    let url = link.uri();
                    let room = runs.len() < LINK_RUNS;
                    match runs.last_mut() {
                        Some(run)
                            if run.row == y && run.col + run.len == start && run.url == url =>
                        {
                            run.len = run.len.saturating_add(width);
                        }
                        _ if room && url.len() <= LINK_BYTES => {
                            runs.push(LinkRun {
                                row: y,
                                col: start,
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

/// Clipboard text as Dawsha 1's terminal pastes it: line breaks are Enter, bracketed when the program asked.
/// Escape and the other control characters go, so nothing inside the text can end the paste.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let clean: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .map(|c| if c == '\n' { '\r' } else { c })
        .collect();
    if bracketed && !clean.is_empty() {
        return format!("\x1b[200~{clean}\x1b[201~").into_bytes();
    }
    clean.into_bytes()
}

/// Text to type into a program as one insertion, as Dawsha 1's `insertionData` builds it. Control characters go, so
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

/// Whether `c` takes two cells.
pub fn is_wide(c: char) -> bool {
    unicode_width::UnicodeWidthChar::width(c) == Some(2)
}
