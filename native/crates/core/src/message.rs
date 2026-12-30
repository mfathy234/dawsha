//! Encoding and decoding of every supervisor/window protocol message.

use crate::handshake::Credential;
use crate::ids::SessionId;
use crate::pane_token::PaneToken;
use crate::recording::{read_entry, write_entry, RecordingEntry};
use crate::snapshot::{Cursor, Delta, LinkRun, Snapshot};
use crate::style::{Color, Look, Run};
use crate::wire::{Reader, WireError, Writer};
use std::error::Error;
use std::fmt;

/// Most items reserved up front for a decoded list, so a hostile count cannot force a huge allocation.
const PREALLOC: usize = 1024;

/// Protocol messages for supervisor and window communication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Hello {
        version: u16,
        credential: Credential,
    },
    Welcome {
        generation: u64,
    },
    Input {
        session: SessionId,
        bytes: Vec<u8>,
    },
    Resize {
        session: SessionId,
        cols: u16,
        rows: u16,
    },
    Snapshot(Snapshot),
    Delta(Delta),
    Exit {
        session: SessionId,
        code: Option<i32>,
    },
    Bye,
    Spawn {
        program: String,
        args: Vec<String>,
        cols: u16,
        rows: u16,
        /// The folder to start in; empty means the supervisor's own folder.
        cwd: String,
    },
    Kill {
        session: SessionId,
    },
    /// The command a session runs, so a window can treat agents differently (for example the
    /// visual-order Arabic that Claude Code prints).
    Info {
        session: SessionId,
        command: String,
    },
    /// The process a session runs and when the supervisor started it, so a window can find the agent session
    /// behind a pane. `pid` is 0 when the process id is not known; `started_at` is Unix milliseconds and `cwd`
    /// the folder the session was started in ("" when none was given).
    Started {
        session: SessionId,
        pid: u32,
        started_at: u64,
        cwd: String,
    },
    /// Window to supervisor: scroll a session's view; positive `lines` go back into the history.
    Scroll {
        session: SessionId,
        lines: i32,
    },
    /// Supervisor to window: how much of the mouse a session's program reads now.
    MouseMode {
        session: SessionId,
        mode: MouseMode,
    },
    /// Window to supervisor: the mouse over a session whose program reads it.
    Mouse {
        session: SessionId,
        input: MouseInput,
    },
    /// Supervisor to window: how many lines a session's view is scrolled back (0 is live).
    Scrolled {
        session: SessionId,
        offset: u32,
    },
    /// Supervisor to window: something the user should know, such as a program that would not start.
    Notice {
        text: String,
    },
    /// Window to supervisor: turn session recording on or off. Sessions started while it is on are recorded
    /// to `folder`; an empty folder means the Dawsha 1 recordings folder. Turning it off ends open recordings.
    SetRecording {
        enabled: bool,
        folder: String,
    },
    /// Window to supervisor: list the recordings in the recordings folder.
    ListRecordings,
    /// Supervisor to window: the recordings found, newest first.
    Recordings {
        entries: Vec<RecordingEntry>,
    },
    /// Window to supervisor: delete these recordings. Ids outside the recordings folder, and recordings
    /// still being written, are skipped.
    DeleteRecordings {
        ids: Vec<String>,
    },
    /// Supervisor to window: how many recordings were deleted.
    Deleted {
        removed: u32,
    },
    /// Window to supervisor: start a session for a specific Ask agent request.
    SpawnAsk {
        request: u64,
        program: String,
        args: Vec<String>,
        cols: u16,
        rows: u16,
        cwd: String,
    },
    /// Window to supervisor: start a session on its own Claude account, whose config folder is `claude_home`. With a
    /// request it is answered like `SpawnAsk`. Only a supervisor that answered with `FEATURE_ACCOUNTS` may be sent this.
    SpawnAs {
        request: Option<u64>,
        program: String,
        args: Vec<String>,
        cols: u16,
        rows: u16,
        cwd: String,
        claude_home: String,
    },
    /// Supervisor to window: the Claude config folder of a session that has its own account. Only a window that asked
    /// with `FEATURE_ACCOUNTS` may be sent this.
    ClaudeHome {
        session: SessionId,
        folder: String,
    },
    /// Supervisor to window: the session started for an Ask agent request, or `None` on failure.
    SpawnAskResult {
        request: u64,
        session: Option<SessionId>,
    },
    /// Window to supervisor: pause or resume one live recording.
    SetRecordingPaused {
        session: SessionId,
        paused: bool,
    },
    /// Supervisor to window: whether one session's recording is currently paused.
    RecordingPaused {
        session: SessionId,
        paused: Option<bool>,
    },
    /// Window to supervisor: rename one live recording without replacing other sidecar details.
    SetRecordingTitle {
        session: SessionId,
        title: String,
    },
    /// Supervisor to window: the result of renaming one live recording.
    RecordingTitleResult {
        session: SessionId,
        title: String,
        error: Option<String>,
    },
    /// Supervisor to window: bounded terminal events captured from shell integration output.
    TerminalEvent {
        session: SessionId,
        event: TerminalEventData,
    },
    /// Supervisor to window: the secret the session's program was started with. Its `Debug` text hides it.
    PaneToken {
        session: SessionId,
        token: PaneToken,
    },
    /// Window to supervisor: send the last `lines` lines of a session's history and screen.
    ReadTail {
        session: SessionId,
        lines: u32,
        request: u64,
    },
    /// Supervisor to window: the answer to `ReadTail`.
    Tail {
        request: u64,
        text: String,
    },
    /// Window to supervisor: type `text` into a session as one insertion, bracketed when its program asked for that.
    PasteText {
        session: SessionId,
        text: String,
    },
    /// Window to supervisor: paste clipboard text into a session, bracketed when its program asked for that and
    /// with its line breaks as Enter when it did not. Only a supervisor that answered with [`PASTES`] reads it.
    Paste {
        session: SessionId,
        text: String,
    },
    /// Supervisor to window: the hyperlinks now on a session's screen, sent when they change.
    Links {
        session: SessionId,
        links: Vec<LinkRun>,
    },
    /// Supervisor to window: the bytes of one image the program printed. Sent only to a window that asked for
    /// images, and drawn where the screen's image link runs stand. Untrusted: it comes from terminal output.
    Image {
        session: SessionId,
        id: u32,
        picture: Picture,
    },
    /// Window to supervisor: send the session's history and screen as styled rows. Only a supervisor that
    /// answered the window's features may be sent this.
    ReadHistory {
        session: SessionId,
        request: u64,
    },
    /// Window to supervisor: drop a session's kept history; the screen and its recording stay. Only a supervisor
    /// that answered with `FEATURE_CLEAR_HISTORY` may be sent this.
    ClearHistory {
        session: SessionId,
    },
    /// Window to supervisor: the terminal's text and ground colours as 0xRRGGBB, for the programs that ask. Only a
    /// supervisor that answered with `FEATURE_COLORS` may be sent this.
    TerminalColors {
        text: u32,
        ground: u32,
    },
    /// Supervisor to window: the answer to `ReadHistory`.
    History {
        request: u64,
        /// The row of `rows` that is the top of the live screen.
        screen_top: u32,
        /// How many rows the view is scrolled back.
        offset: u32,
        rows: Vec<HistoryRow>,
    },
}

/// One screen row of the history.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryRow {
    pub text: String,
    pub runs: Vec<Run>,
    /// The row continues the one above it.
    pub wrapped: bool,
    /// When it was written, Unix milliseconds; 0 when not known.
    pub at: u64,
}

/// An image as the program sent it, with the size it is to be drawn at.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    /// True for sixel data, false for an image file (PNG, JPEG or GIF).
    pub sixel: bool,
    pub width: u16,
    pub height: u16,
    pub data: std::sync::Arc<Vec<u8>>,
}

/// The data is terminal output, so it is never printed.
impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Picture({}x{}, {} bytes)",
            self.width,
            self.height,
            self.data.len()
        )
    }
}

/// Set in a `Welcome` a window sends after connecting. A supervisor from before this ignores a `Welcome`; a newer
/// one answers with a `Welcome` carrying the same bit, and only then may either side use messages 33 and up.
pub const FEATURES: u64 = 1 << 63;
const FEATURE_IMAGES: u64 = 1 << 62;
/// Set in a supervisor's `Welcome` answer when it takes `ClearHistory`.
pub const FEATURE_CLEAR_HISTORY: u64 = 1 << 61;
/// Set in a supervisor's `Welcome` answer when it takes `TerminalColors`.
pub const FEATURE_COLORS: u64 = 1 << 60;
/// Set by both sides: the supervisor takes `SpawnAs`, the window reads `ClaudeHome`.
pub const FEATURE_ACCOUNTS: u64 = 1 << 59;
/// How much of the mouse a program reads, from nothing to every movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum MouseMode {
    #[default]
    Off,
    /// A full screen without a mouse: the wheel presses the arrow keys.
    WheelKeys,
    Clicks,
    Drag,
    Motion,
}

/// What the mouse did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseKind {
    Press,
    Release,
    /// Moved with the left button held.
    Drag,
    /// Moved with no button held.
    Move,
    /// Notches turned; positive is away from the person (up).
    Wheel(i32),
}

/// The left button, the pointer or the wheel at one cell of a session's screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseInput {
    pub kind: MouseKind,
    pub col: u16,
    pub row: u16,
    /// Shift 4, Alt 8, Ctrl 16.
    pub modifiers: u8,
}

/// Set in a supervisor's answer when it reads [`Message::Paste`].
pub const PASTES: u64 = 1;
/// The largest image data one message carries.
pub const IMAGE_BYTE_LIMIT: usize = 8_000_000;
/// The most rows one history answer carries.
pub const HISTORY_ROW_LIMIT: usize = 5_000;

/// The window's features and the size of one terminal cell in pixels, as a `Welcome` carries them.
pub fn window_features(images: bool, cell_w: u16, cell_h: u16) -> Message {
    let images = if images { FEATURE_IMAGES } else { 0 };
    Message::Welcome {
        generation: FEATURES
            | FEATURE_ACCOUNTS
            | images
            | u64::from(cell_w) << 16
            | u64::from(cell_h),
    }
}

/// Reads [`window_features`]: whether images are wanted and the cell size.
pub fn read_features(generation: u64) -> Option<(bool, u16, u16)> {
    (generation & FEATURES != 0).then_some((
        generation & FEATURE_IMAGES != 0,
        (generation >> 16) as u16,
        generation as u16,
    ))
}

/// A terminal event delivered with its owning session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalEventData {
    /// OSC 9;4 taskbar progress.
    Progress { state: u8, percent: u8 },
    /// A shell integration command completion. The command is never inferred from typed keys.
    CommandFinished {
        exit_code: i32,
        duration_ms: u64,
        command: String,
        folder: String,
    },
    /// OSC 7 working directory.
    Directory(String),
}

/// Errors encountered during message decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageError {
    UnknownTag(u8),
    Malformed,
}

impl fmt::Display for MessageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MessageError::UnknownTag(tag) => write!(f, "Unknown tag: {}", tag),
            MessageError::Malformed => write!(f, "Malformed message"),
        }
    }
}

impl Error for MessageError {}

impl From<WireError> for MessageError {
    fn from(_: WireError) -> Self {
        MessageError::Malformed
    }
}

/// Encodes a `Message` into a big-endian binary format.
pub fn encode(message: &Message) -> Vec<u8> {
    let mut w = Writer::new();
    match message {
        Message::Hello {
            version,
            credential,
        } => {
            w.u8(1);
            w.u16(*version);
            for b in credential.0 {
                w.u8(b);
            }
        }
        Message::Welcome { generation } => {
            w.u8(2);
            w.u64(*generation);
        }
        Message::Input { session, bytes } => {
            w.u8(3);
            w.u64(session.0);
            w.bytes(bytes);
        }
        Message::Resize {
            session,
            cols,
            rows,
        } => {
            w.u8(4);
            w.u64(session.0);
            w.u16(*cols);
            w.u16(*rows);
        }
        Message::Snapshot(s) => {
            w.u8(5);
            write_snapshot(&mut w, s);
        }
        Message::Delta(d) => {
            w.u8(6);
            write_delta(&mut w, d);
        }
        Message::Exit { session, code } => {
            w.u8(7);
            w.u64(session.0);
            match code {
                Some(c) => {
                    w.bool(true);
                    w.u32(*c as u32);
                }
                None => w.bool(false),
            }
        }
        Message::Bye => {
            w.u8(8);
        }
        Message::Spawn {
            program,
            args,
            cols,
            rows,
            cwd,
        } => {
            w.u8(9);
            w.str(program);
            w.u32(u32::try_from(args.len()).unwrap_or(u32::MAX));
            for arg in args {
                w.str(arg);
            }
            w.u16(*cols);
            w.u16(*rows);
            w.str(cwd);
        }
        Message::Notice { text } => {
            w.u8(14);
            w.str(text);
        }
        Message::Kill { session } => {
            w.u8(10);
            w.u64(session.0);
        }
        Message::Info { session, command } => {
            w.u8(11);
            w.u64(session.0);
            w.str(command);
        }
        Message::Started {
            session,
            pid,
            started_at,
            cwd,
        } => {
            w.u8(20);
            w.u64(session.0);
            w.u32(*pid);
            w.u64(*started_at);
            w.str(cwd);
        }
        Message::Scroll { session, lines } => {
            w.u8(12);
            w.u64(session.0);
            w.u32(u32::from_be_bytes(lines.to_be_bytes()));
        }
        Message::MouseMode { session, mode } => {
            w.u8(39);
            w.u64(session.0);
            w.u8(*mode as u8);
        }
        Message::Mouse { session, input } => {
            let (kind, turn) = match input.kind {
                MouseKind::Press => (0, 0),
                MouseKind::Release => (1, 0),
                MouseKind::Drag => (2, 0),
                MouseKind::Move => (3, 0),
                MouseKind::Wheel(turn) => (4, turn),
            };
            w.u8(40);
            w.u64(session.0);
            w.u8(kind);
            w.u32(u32::from_be_bytes(turn.to_be_bytes()));
            w.u32(u32::from(input.col));
            w.u32(u32::from(input.row));
            w.u8(input.modifiers);
        }
        Message::Scrolled { session, offset } => {
            w.u8(13);
            w.u64(session.0);
            w.u32(*offset);
        }
        Message::SetRecording { enabled, folder } => {
            w.u8(15);
            w.bool(*enabled);
            w.str(folder);
        }
        Message::ListRecordings => w.u8(16),
        Message::Recordings { entries } => {
            w.u8(17);
            w.u32(u32::try_from(entries.len()).unwrap_or(u32::MAX));
            for entry in entries {
                write_entry(&mut w, entry);
            }
        }
        Message::DeleteRecordings { ids } => {
            w.u8(18);
            w.u32(u32::try_from(ids.len()).unwrap_or(u32::MAX));
            for id in ids {
                w.str(id);
            }
        }
        Message::Deleted { removed } => {
            w.u8(19);
            w.u32(*removed);
        }
        Message::SpawnAsk {
            request,
            program,
            args,
            cols,
            rows,
            cwd,
        } => {
            w.u8(22);
            w.u64(*request);
            w.str(program);
            w.u32(u32::try_from(args.len()).unwrap_or(u32::MAX));
            for arg in args {
                w.str(arg);
            }
            w.u16(*cols);
            w.u16(*rows);
            w.str(cwd);
        }
        Message::SpawnAs {
            request,
            program,
            args,
            cols,
            rows,
            cwd,
            claude_home,
        } => {
            w.u8(41);
            w.bool(request.is_some());
            w.u64(request.unwrap_or(0));
            w.str(program);
            w.u32(u32::try_from(args.len()).unwrap_or(u32::MAX));
            for arg in args {
                w.str(arg);
            }
            w.u16(*cols);
            w.u16(*rows);
            w.str(cwd);
            w.str(claude_home);
        }
        Message::ClaudeHome { session, folder } => {
            w.u8(42);
            w.u64(session.0);
            w.str(folder);
        }
        Message::SpawnAskResult { request, session } => {
            w.u8(23);
            w.u64(*request);
            match session {
                Some(session) => {
                    w.bool(true);
                    w.u64(session.0);
                }
                None => w.bool(false),
            }
        }
        Message::SetRecordingPaused { session, paused } => {
            w.u8(24);
            w.u64(session.0);
            w.bool(*paused);
        }
        Message::RecordingPaused { session, paused } => {
            w.u8(25);
            w.u64(session.0);
            w.bool(paused.is_some());
            if let Some(paused) = paused {
                w.bool(*paused);
            }
        }
        Message::SetRecordingTitle { session, title } => {
            w.u8(26);
            w.u64(session.0);
            w.str(title);
        }
        Message::RecordingTitleResult {
            session,
            title,
            error,
        } => {
            w.u8(27);
            w.u64(session.0);
            w.str(title);
            w.bool(error.is_some());
            if let Some(error) = error {
                w.str(error);
            }
        }
        Message::TerminalEvent { session, event } => {
            w.u8(21);
            w.u64(session.0);
            match event {
                TerminalEventData::Progress { state, percent } => {
                    w.u8(1);
                    w.u8(*state);
                    w.u8(*percent);
                }
                TerminalEventData::CommandFinished {
                    exit_code,
                    duration_ms,
                    command,
                    folder,
                } => {
                    w.u8(2);
                    w.u32(u32::from_be_bytes(exit_code.to_be_bytes()));
                    w.u64(*duration_ms);
                    w.str(command);
                    w.str(folder);
                }
                TerminalEventData::Directory(folder) => {
                    w.u8(3);
                    w.str(folder);
                }
            }
        }
        Message::PaneToken { session, token } => {
            w.u8(28);
            w.u64(session.0);
            for b in token.bytes() {
                w.u8(*b);
            }
        }
        Message::ReadTail {
            session,
            lines,
            request,
        } => {
            w.u8(29);
            w.u64(session.0);
            w.u32(*lines);
            w.u64(*request);
        }
        Message::Tail { request, text } => {
            w.u8(30);
            w.u64(*request);
            w.str(text);
        }
        Message::PasteText { session, text } => {
            w.u8(31);
            w.u64(session.0);
            w.str(text);
        }
        Message::Paste { session, text } => {
            w.u8(36);
            w.u64(session.0);
            w.str(text);
        }
        Message::Links { session, links } => {
            w.u8(32);
            w.u64(session.0);
            w.u16(u16::try_from(links.len()).unwrap_or(u16::MAX));
            for link in links.iter().take(usize::from(u16::MAX)) {
                w.u16(link.row);
                w.u16(link.col);
                w.u16(link.len);
                w.str(&link.url);
            }
        }
        Message::Image {
            session,
            id,
            picture,
        } => {
            w.u8(33);
            w.u64(session.0);
            w.u32(*id);
            w.bool(picture.sixel);
            w.u16(picture.width);
            w.u16(picture.height);
            w.bytes(&picture.data);
        }
        Message::ClearHistory { session } => {
            w.u8(37);
            w.u64(session.0);
        }
        Message::TerminalColors { text, ground } => {
            w.u8(38);
            w.u32(*text);
            w.u32(*ground);
        }
        Message::ReadHistory { session, request } => {
            w.u8(34);
            w.u64(session.0);
            w.u64(*request);
        }
        Message::History {
            request,
            screen_top,
            offset,
            rows,
        } => {
            w.u8(35);
            w.u64(*request);
            w.u32(*screen_top);
            w.u32(*offset);
            w.u32(u32::try_from(rows.len()).unwrap_or(u32::MAX));
            for row in rows {
                w.str(&row.text);
                w.bool(row.wrapped);
                w.u64(row.at);
            }
            let runs: Vec<Vec<Run>> = rows.iter().map(|row| row.runs.clone()).collect();
            write_styles(&mut w, &runs);
        }
    }
    w.finish()
}

fn read_args(r: &mut Reader) -> Result<Vec<String>, MessageError> {
    let count = r.u32()?;
    if count > 1_000_000 {
        return Err(WireError::BadValue.into());
    }
    let mut args = Vec::with_capacity((count as usize).min(PREALLOC));
    for _ in 0..count {
        args.push(r.str()?.to_string());
    }
    Ok(args)
}

/// Decodes a `Message` from a big-endian binary format.
pub fn decode(bytes: &[u8]) -> Result<Message, MessageError> {
    if bytes.is_empty() {
        return Err(MessageError::Malformed);
    }
    let mut r = Reader::new(bytes);
    let tag = match r.u8() {
        Ok(t) => t,
        Err(_) => return Err(MessageError::Malformed),
    };

    let msg = match tag {
        1 => {
            let version = r.u16()?;
            let mut cred_bytes = [0u8; 32];
            for b in cred_bytes.iter_mut() {
                *b = r.u8()?;
            }
            Message::Hello {
                version,
                credential: Credential(cred_bytes),
            }
        }
        2 => Message::Welcome {
            generation: r.u64()?,
        },
        3 => Message::Input {
            session: SessionId(r.u64()?),
            bytes: r.bytes()?.to_vec(),
        },
        4 => Message::Resize {
            session: SessionId(r.u64()?),
            cols: r.u16()?,
            rows: r.u16()?,
        },
        5 => Message::Snapshot(read_snapshot(&mut r)?),
        6 => Message::Delta(read_delta(&mut r)?),
        7 => {
            let session = SessionId(r.u64()?);
            let present = r.bool()?;
            let code = if present { Some(r.u32()? as i32) } else { None };
            Message::Exit { session, code }
        }
        8 => Message::Bye,
        9 => {
            let program = r.str()?.to_string();
            let count = r.u32()?;
            if count > 1_000_000 {
                return Err(WireError::BadValue.into());
            }
            let mut args = Vec::with_capacity((count as usize).min(PREALLOC));
            for _ in 0..count {
                args.push(r.str()?.to_string());
            }
            let cols = r.u16()?;
            let rows = r.u16()?;
            let cwd = r.str()?.to_string();
            Message::Spawn {
                program,
                args,
                cols,
                rows,
                cwd,
            }
        }
        14 => Message::Notice {
            text: r.str()?.to_string(),
        },
        10 => Message::Kill {
            session: SessionId(r.u64()?),
        },
        11 => Message::Info {
            session: SessionId(r.u64()?),
            command: r.str()?.to_string(),
        },
        20 => Message::Started {
            session: SessionId(r.u64()?),
            pid: r.u32()?,
            started_at: r.u64()?,
            cwd: r.str()?.to_string(),
        },
        12 => Message::Scroll {
            session: SessionId(r.u64()?),
            lines: i32::from_be_bytes(r.u32()?.to_be_bytes()),
        },
        39 => Message::MouseMode {
            session: SessionId(r.u64()?),
            mode: match r.u8()? {
                0 => MouseMode::Off,
                1 => MouseMode::WheelKeys,
                2 => MouseMode::Clicks,
                3 => MouseMode::Drag,
                4 => MouseMode::Motion,
                _ => return Err(WireError::BadValue.into()),
            },
        },
        40 => {
            let session = SessionId(r.u64()?);
            let kind = r.u8()?;
            let turn = i32::from_be_bytes(r.u32()?.to_be_bytes());
            let (col, row) = (r.u32()?, r.u32()?);
            let cell = |at: u32| u16::try_from(at).map_err(|_| WireError::BadValue);
            Message::Mouse {
                session,
                input: MouseInput {
                    kind: match kind {
                        0 => MouseKind::Press,
                        1 => MouseKind::Release,
                        2 => MouseKind::Drag,
                        3 => MouseKind::Move,
                        4 => MouseKind::Wheel(turn),
                        _ => return Err(WireError::BadValue.into()),
                    },
                    col: cell(col)?,
                    row: cell(row)?,
                    modifiers: r.u8()?,
                },
            }
        }
        13 => Message::Scrolled {
            session: SessionId(r.u64()?),
            offset: r.u32()?,
        },
        15 => Message::SetRecording {
            enabled: r.bool()?,
            folder: r.str()?.to_string(),
        },
        16 => Message::ListRecordings,
        17 => {
            let count = r.u32()?;
            if count > 1_000_000 {
                return Err(WireError::BadValue.into());
            }
            let mut entries = Vec::with_capacity((count as usize).min(PREALLOC));
            for _ in 0..count {
                entries.push(read_entry(&mut r)?);
            }
            Message::Recordings { entries }
        }
        18 => {
            let count = r.u32()?;
            if count > 1_000_000 {
                return Err(WireError::BadValue.into());
            }
            let mut ids = Vec::with_capacity((count as usize).min(PREALLOC));
            for _ in 0..count {
                ids.push(r.str()?.to_string());
            }
            Message::DeleteRecordings { ids }
        }
        19 => Message::Deleted { removed: r.u32()? },
        24 => Message::SetRecordingPaused {
            session: SessionId(r.u64()?),
            paused: r.bool()?,
        },
        25 => {
            let session = SessionId(r.u64()?);
            let paused = if r.bool()? { Some(r.bool()?) } else { None };
            Message::RecordingPaused { session, paused }
        }
        26 => Message::SetRecordingTitle {
            session: SessionId(r.u64()?),
            title: r.str()?.to_string(),
        },
        27 => {
            let session = SessionId(r.u64()?);
            let title = r.str()?.to_string();
            let error = if r.bool()? {
                Some(r.str()?.to_string())
            } else {
                None
            };
            Message::RecordingTitleResult {
                session,
                title,
                error,
            }
        }
        21 => {
            let session = SessionId(r.u64()?);
            let event = match r.u8()? {
                1 => {
                    let state = r.u8()?;
                    let percent = r.u8()?;
                    if state > 4 || percent > 100 {
                        return Err(WireError::BadValue.into());
                    }
                    TerminalEventData::Progress { state, percent }
                }
                2 => {
                    let exit_code = i32::from_be_bytes(r.u32()?.to_be_bytes());
                    let duration_ms = r.u64()?;
                    let command = r.str()?.to_string();
                    let folder = r.str()?.to_string();
                    if command.len() > 4096 || folder.len() > 4096 {
                        return Err(WireError::BadValue.into());
                    }
                    TerminalEventData::CommandFinished {
                        exit_code,
                        duration_ms,
                        command,
                        folder,
                    }
                }
                3 => {
                    let folder = r.str()?.to_string();
                    if folder.len() > 4096 {
                        return Err(WireError::BadValue.into());
                    }
                    TerminalEventData::Directory(folder)
                }
                _ => return Err(WireError::BadValue.into()),
            };
            Message::TerminalEvent { session, event }
        }
        22 => {
            let request = r.u64()?;
            let program = r.str()?.to_string();
            Message::SpawnAsk {
                request,
                program,
                args: read_args(&mut r)?,
                cols: r.u16()?,
                rows: r.u16()?,
                cwd: r.str()?.to_string(),
            }
        }
        41 => {
            let asked = r.bool()?;
            let request = r.u64()?;
            Message::SpawnAs {
                request: asked.then_some(request),
                program: r.str()?.to_string(),
                args: read_args(&mut r)?,
                cols: r.u16()?,
                rows: r.u16()?,
                cwd: r.str()?.to_string(),
                claude_home: r.str()?.to_string(),
            }
        }
        42 => Message::ClaudeHome {
            session: SessionId(r.u64()?),
            folder: r.str()?.to_string(),
        },
        23 => {
            let request = r.u64()?;
            let session = if r.bool()? {
                Some(SessionId(r.u64()?))
            } else {
                None
            };
            Message::SpawnAskResult { request, session }
        }
        28 => {
            let session = SessionId(r.u64()?);
            let mut bytes = [0u8; 32];
            for b in bytes.iter_mut() {
                *b = r.u8()?;
            }
            Message::PaneToken {
                session,
                token: PaneToken::new(bytes),
            }
        }
        29 => Message::ReadTail {
            session: SessionId(r.u64()?),
            lines: r.u32()?,
            request: r.u64()?,
        },
        30 => Message::Tail {
            request: r.u64()?,
            text: r.str()?.to_string(),
        },
        31 => Message::PasteText {
            session: SessionId(r.u64()?),
            text: r.str()?.to_string(),
        },
        36 => Message::Paste {
            session: SessionId(r.u64()?),
            text: r.str()?.to_string(),
        },
        32 => {
            let session = SessionId(r.u64()?);
            let count = r.u16()?;
            let mut links = Vec::new();
            for _ in 0..count {
                links.push(LinkRun {
                    row: r.u16()?,
                    col: r.u16()?,
                    len: r.u16()?,
                    url: r.str()?.to_string(),
                });
            }
            Message::Links { session, links }
        }
        33 => {
            let session = SessionId(r.u64()?);
            let id = r.u32()?;
            let sixel = r.bool()?;
            let width = r.u16()?;
            let height = r.u16()?;
            let data = r.bytes()?;
            if data.len() > IMAGE_BYTE_LIMIT {
                return Err(WireError::BadValue.into());
            }
            Message::Image {
                session,
                id,
                picture: Picture {
                    sixel,
                    width,
                    height,
                    data: std::sync::Arc::new(data.to_vec()),
                },
            }
        }
        37 => Message::ClearHistory {
            session: SessionId(r.u64()?),
        },
        38 => Message::TerminalColors {
            text: r.u32()?,
            ground: r.u32()?,
        },
        34 => Message::ReadHistory {
            session: SessionId(r.u64()?),
            request: r.u64()?,
        },
        35 => {
            let request = r.u64()?;
            let screen_top = r.u32()?;
            let offset = r.u32()?;
            let count = r.u32()? as usize;
            if count > HISTORY_ROW_LIMIT {
                return Err(WireError::BadValue.into());
            }
            let mut rows = Vec::with_capacity(count.min(PREALLOC));
            for _ in 0..count {
                rows.push(HistoryRow {
                    text: r.str()?.to_string(),
                    wrapped: r.bool()?,
                    at: r.u64()?,
                    runs: Vec::new(),
                });
            }
            let styles = read_styles(&mut r, rows.len())?;
            for (row, runs) in rows.iter_mut().zip(styles) {
                row.runs = runs;
            }
            Message::History {
                request,
                screen_top,
                offset,
                rows,
            }
        }
        _ => return Err(MessageError::UnknownTag(tag)),
    };

    r.finish().map_err(|_| MessageError::Malformed)?;
    Ok(msg)
}

fn write_cursor(w: &mut Writer, c: Cursor) {
    w.u16(c.row);
    w.u16(c.col);
}

fn read_cursor(r: &mut Reader) -> Result<Cursor, WireError> {
    Ok(Cursor {
        row: r.u16()?,
        col: r.u16()?,
    })
}

fn write_snapshot(w: &mut Writer, s: &Snapshot) {
    w.u64(s.session.0);
    w.u64(s.generation);
    w.u64(s.seq);
    w.u16(s.cols);
    w.u16(s.rows);
    w.u32(u32::try_from(s.lines.len()).unwrap_or(u32::MAX));
    for line in &s.lines {
        w.str(line);
    }
    write_styles(w, &s.styles);
    write_cursor(w, s.cursor);
}

fn read_snapshot(r: &mut Reader) -> Result<Snapshot, WireError> {
    let session = SessionId(r.u64()?);
    let generation = r.u64()?;
    let seq = r.u64()?;
    let cols = r.u16()?;
    let rows = r.u16()?;
    let count = r.u32()?;
    if count > 1_000_000 {
        return Err(WireError::BadValue);
    }
    let mut lines = Vec::with_capacity((count as usize).min(PREALLOC));
    for _ in 0..count {
        lines.push(r.str()?.to_string());
    }
    if lines.len() != usize::from(rows) {
        return Err(WireError::BadValue);
    }
    let styles = read_styles(r, lines.len())?;
    let cursor = read_cursor(r)?;
    Ok(Snapshot {
        session,
        generation,
        seq,
        cols,
        rows,
        lines,
        styles,
        cursor,
    })
}

fn write_delta(w: &mut Writer, d: &Delta) {
    w.u64(d.session.0);
    w.u64(d.generation);
    w.u64(d.seq);
    w.u32(u32::try_from(d.rows.len()).unwrap_or(u32::MAX));
    for (idx, s) in &d.rows {
        w.u16(*idx);
        w.str(s);
    }
    write_styles(w, &d.styles);
    write_cursor(w, d.cursor);
}

fn read_delta(r: &mut Reader) -> Result<Delta, WireError> {
    let session = SessionId(r.u64()?);
    let generation = r.u64()?;
    let seq = r.u64()?;
    let count = r.u32()?;
    if count > 1_000_000 {
        return Err(WireError::BadValue);
    }
    let mut rows = Vec::with_capacity((count as usize).min(PREALLOC));
    for _ in 0..count {
        let idx = r.u16()?;
        let s = r.str()?;
        rows.push((idx, s.to_string()));
    }
    let styles = read_styles(r, rows.len())?;
    let cursor = read_cursor(r)?;
    Ok(Delta {
        session,
        generation,
        seq,
        rows,
        styles,
        cursor,
    })
}

/// Style runs per row: a row count, then for each row a run count and its runs.
fn write_styles(w: &mut Writer, styles: &[Vec<Run>]) {
    w.u32(u32::try_from(styles.len()).unwrap_or(u32::MAX));
    for runs in styles {
        w.u16(u16::try_from(runs.len()).unwrap_or(u16::MAX));
        for run in runs.iter().take(usize::from(u16::MAX)) {
            w.u16(run.len);
            w.u32(run.look.fg.to_u32());
            w.u32(run.look.bg.to_u32());
            w.u8(run.look.flags);
        }
    }
}

/// Reads what [`write_styles`] wrote; there are never more style rows than text rows.
fn read_styles(r: &mut Reader, max_rows: usize) -> Result<Vec<Vec<Run>>, WireError> {
    let count = usize::try_from(r.u32()?).map_err(|_| WireError::BadValue)?;
    if count > max_rows {
        return Err(WireError::BadValue);
    }
    let mut styles = Vec::with_capacity(count.min(PREALLOC));
    for _ in 0..count {
        let runs = usize::from(r.u16()?);
        let mut row = Vec::with_capacity(runs.min(PREALLOC));
        for _ in 0..runs {
            let len = r.u16()?;
            let fg = Color::from_u32(r.u32()?).ok_or(WireError::BadValue)?;
            let bg = Color::from_u32(r.u32()?).ok_or(WireError::BadValue)?;
            let flags = r.u8()?;
            row.push(Run {
                len,
                look: Look { fg, bg, flags },
            });
        }
        styles.push(row);
    }
    Ok(styles)
}
