//! The text a chat hands an agent when it moves to it: the whole chat on a first join, the turns it missed on a return. Over
//! the budget the oldest tool rows go first, then the oldest long replies are cut short; the user's messages are never cut.

use crate::chat::{Row, RowKind, RELAY_MARK};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// What an agent is given on joining, in tokens (about four characters each).
pub const BUDGET_TOKENS: usize = 30_000;
/// A handover up to this size is typed in with the message; anything longer is written to a file it reads.
pub const INLINE_MAX: usize = 6_000;
/// How much of a long reply is kept when the budget is tight.
pub const REPLY_HEAD_CHARS: usize = 700;
/// The largest handover transcript written to a relay file, in UTF-8 bytes.
pub const RELAY_FILE_MAX_BYTES: usize = 2_000_000;

/// How a past command is told, so a small model does not take it for the way to answer.
const ALREADY_RAN: &str = "this already ran, with a tool:";
const ENDING: &str = "To change a file or run something, call your own tools. A command written in your answer does nothing, and nothing is done until a tool did it.\nThe user's next message is below.";

/// The handover text and what it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handover {
    pub text: String,
    /// The user turns the agent was given.
    pub turns: usize,
    /// The text's size in tokens, estimated.
    pub tokens: usize,
    /// True when the oldest tool output had to be left out or a reply cut short.
    pub trimmed: bool,
    /// True for a first join, false for a return.
    pub joined: bool,
}

/// How the text reaches the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// Typed in as the message.
    Inline,
    /// Written to a file the message points at.
    File,
}

/// Estimated tokens for a text (about four characters each).
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// "~18k", "~1.2k", "~340".
pub fn format_tokens(tokens: usize) -> String {
    if tokens < 1000 {
        return format!("~{}", ((tokens.max(1) + 5) / 10) * 10);
    }
    if tokens < 9950 {
        let tenths = (tokens + 50) / 100;
        format!("~{}.{}k", tenths / 10, tenths % 10)
    } else {
        format!("~{}k", (tokens + 500) / 1000)
    }
}

fn turn_word(count: usize) -> &'static str {
    if count == 1 {
        "turn"
    } else {
        "turns"
    }
}

/// What an agent that has never been in the chat is given: all of it.
pub fn join_handover(project: &str, rows: &[Row]) -> Handover {
    let turns = user_turns(rows);
    let (body, trimmed) = render(rows, BUDGET_TOKENS * 4);
    let authors = answerers(rows);
    let who = if authors.is_empty() {
        String::new()
    } else {
        format!(", answered by {}", authors.join(" and "))
    };
    let place = if project.is_empty() {
        "this project"
    } else {
        project
    };
    let mut lines = vec![
        format!("{RELAY_MARK} You are joining a chat that is already under way in {place}."),
        format!(
            "It has {turns} {}{who}. You are now the active agent: the next message from the user is for you.",
            turn_word(turns)
        ),
        "Below is the whole conversation: the user's messages in full, every answer and the commands that ran. Treat it as your own memory and do not redo finished work.".into(),
    ];
    if trimmed {
        lines.push(
            "To fit, the oldest tool output was cut. The user's messages are all intact.".into(),
        );
    }
    lines.push(String::new());
    lines.push("--- conversation ---".into());
    lines.push(body);
    lines.push("--- end of conversation ---".into());
    lines.extend(files_block(
        rows,
        "Files changed in this chat (read them before you edit them):",
    ));
    lines.push(String::new());
    lines.push(ENDING.into());
    let text = lines.join("\n");
    Handover {
        tokens: estimate_tokens(&text),
        text,
        turns,
        trimmed,
        joined: true,
    }
}

/// What an agent that comes back is given on top of its own session: the turns it missed, and who handled them.
pub fn catch_up_handover(missed: &[Row], others: &[String]) -> Handover {
    let turns = user_turns(missed);
    let (body, trimmed) = render(missed, BUDGET_TOKENS * 4);
    let handled = if others.is_empty() {
        "another agent".to_string()
    } else {
        others.join(", ")
    };
    let mut parts = vec![if turns == 0 {
        format!(
            "{RELAY_MARK} You are the active agent again. Nothing was said while you were away."
        )
    } else {
        format!(
            "{RELAY_MARK} You are the active agent again. While you were away {handled} handled {turns} {}, so your own memory of this chat ends before them.",
            turn_word(turns)
        )
    }];
    if trimmed {
        parts.push(
            "To fit, the oldest tool output was cut. The user's messages are all intact.".into(),
        );
    }
    if turns > 0 {
        parts.push(format!("--- what you missed ---\n{body}\n--- end ---"));
    }
    parts.extend(files_block(
        missed,
        "Files changed while you were away (your memory of them is out of date, so read them again before editing):",
    ));
    parts.push(ENDING.into());
    let text = parts.join("\n");
    Handover {
        tokens: estimate_tokens(&text),
        text,
        turns,
        trimmed,
        joined: false,
    }
}

/// How many changed files a handover names.
const FILES_MAX: usize = 40;

/// The files the rows' tool calls changed, each once, under `title`.
fn files_block(rows: &[Row], title: &str) -> Option<String> {
    let mut files: Vec<&str> = Vec::new();
    for call in rows.iter().filter_map(|row| row.tool.as_deref()) {
        let path = call.path.as_deref().filter(|_| call.change.is_some());
        if let Some(path) = path.filter(|path| !files.contains(path)) {
            files.push(path);
        }
    }
    if files.is_empty() {
        return None;
    }
    let extra = files.len().saturating_sub(FILES_MAX);
    let mut lines = vec![title.to_string()];
    lines.extend(files.iter().take(FILES_MAX).map(|path| format!("- {path}")));
    if extra > 0 {
        lines.push(format!("- and {extra} more"));
    }
    Some(lines.join("\n"))
}

/// The quiet line the chat shows when another model takes over.
pub fn divider_text(model: &str, handover: &Handover) -> String {
    if handover.joined {
        return format!("{model} joined with the whole chat");
    }
    match handover.turns {
        0 => format!("{model} is answering now"),
        1 => format!("{model} caught up on 1 message"),
        turns => format!("{model} caught up on {turns} messages"),
    }
}

/// How a handover reaches the agent: one that is short enough is typed in, since a small model may skip a file it is told
/// to read; anything longer is a file.
pub fn delivery(handover: &Handover) -> Delivery {
    if handover.text.chars().count() <= INLINE_MAX {
        Delivery::Inline
    } else {
        Delivery::File
    }
}

/// The one prompt an agent gets: the handover, typed in or in the file at `path`, and then the person's message. The
/// thread shows the message alone; `resend` keeps it out of the thread, which already shows it.
pub fn prompt(handover: &Handover, path: Option<&Path>, message: &str, resend: bool) -> String {
    let context = match path {
        None if !handover.joined && handover.turns == 0 => {
            format!("{RELAY_MARK} You are answering now.")
        }
        None => handover.text.clone(),
        Some(path) => {
            let lead = if handover.joined {
                "You are joining a chat that is already under way and you are now the active agent."
            } else {
                "You are the active agent again."
            };
            format!(
                "{RELAY_MARK} {lead} Read the file \"{}\" first: it holds {} {} of the chat. Then answer the user's message below.",
                path.display(),
                handover.turns,
                turn_word(handover.turns)
            )
        }
    };
    let mark = if resend {
        "Answer the user's last message again:"
    } else {
        crate::model_list::MESSAGE_MARK
    };
    format!("{context}\n\n{mark} {message}")
}

/// Writes a handover to `dir`, creating the folder when it is missing, and returns the file's path.
pub fn write_handover(dir: &Path, relay_id: &str, name: &str, text: &str) -> io::Result<PathBuf> {
    if text.len() > RELAY_FILE_MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The conversation is too large to hand over.",
        ));
    }
    if relay_id.is_empty()
        || !relay_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        || Path::new(name).components().count() != 1
        || Path::new(name).file_name().is_none()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The relay file name is not valid.",
        ));
    }
    let relay = dir.join(relay_id);
    fs::create_dir_all(&relay)?;
    let path = relay.join(name);
    fs::write(&path, text)?;
    prune_relay(&relay)?;
    Ok(path)
}

fn prune_relay(dir: &Path) -> io::Result<()> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let modified = entry.metadata()?.modified()?;
        files.push((modified, entry.path()));
    }
    files.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| right.1.cmp(&left.1)));
    for (_, path) in files.into_iter().skip(30) {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn user_turns(rows: &[Row]) -> usize {
    rows.iter().filter(|row| row.kind == RowKind::User).count()
}

fn answerers(rows: &[Row]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for row in rows.iter().filter(|row| row.kind == RowKind::Reply) {
        if !names.contains(&row.who) {
            names.push(row.who.clone());
        }
    }
    names
}

struct Piece {
    kind: RowKind,
    text: String,
}

fn clip(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let head: String = text.chars().take(limit.saturating_sub(3)).collect();
    format!("{head}...")
}

fn piece_of(row: &Row) -> Option<Piece> {
    let text = match row.kind {
        RowKind::Divider | RowKind::Notice => return None,
        RowKind::User => format!("User: {}", row.text.trim()),
        RowKind::Reply => format!("{}: {}", row.who, row.text.trim()),
        RowKind::Tool => format!("  ({ALREADY_RAN} {})", row.text.trim()),
    };
    Some(Piece {
        kind: row.kind,
        text,
    })
}

/// The rows as plain lines within `budget_chars`. Returns the text and whether anything was left out or cut.
fn render(rows: &[Row], budget_chars: usize) -> (String, bool) {
    let mut pieces: Vec<Piece> = rows.iter().filter_map(piece_of).collect();
    let mut total: usize = pieces
        .iter()
        .map(|piece| piece.text.chars().count() + 1)
        .sum();
    let mut trimmed = false;
    for piece in pieces.iter_mut() {
        if total <= budget_chars {
            break;
        }
        if piece.kind == RowKind::Tool && !piece.text.is_empty() {
            total -= piece.text.chars().count() + 1;
            piece.text.clear();
            trimmed = true;
        }
    }
    for piece in pieces.iter_mut() {
        if total <= budget_chars {
            break;
        }
        let length = piece.text.chars().count();
        if piece.kind == RowKind::Reply && length > REPLY_HEAD_CHARS {
            let shortened = format!("{} [shortened]", clip(&piece.text, REPLY_HEAD_CHARS));
            total = total - length + shortened.chars().count();
            piece.text = shortened;
            trimmed = true;
        }
    }
    let body = pieces
        .iter()
        .filter(|piece| !piece.text.is_empty())
        .map(|piece| piece.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    (body, trimmed)
}
