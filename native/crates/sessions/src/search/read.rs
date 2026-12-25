//! Reads what a log gained, a block at a time, and keeps only the records that can hold a message, so tool output
//! is never parsed.

use dawsha_chat::Turn;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

/// How much of a log is held in memory at once.
pub(super) const BLOCK: u64 = 2 * 1024 * 1024;
/// A record longer than this is passed over.
const LINE_MAX: u64 = 32 * 1024 * 1024;

/// Whether a record can be a message of the person or the agent.
fn worth(agent: &str, line: &str) -> bool {
    let has = |part: &str| line.contains(part);
    match agent {
        "claude" => {
            !has("\"isMeta\":true")
                && !has("\"type\":\"tool_result\"")
                && (has("\"type\":\"user\"")
                    || has("\"type\":\"assistant\"") && has("\"type\":\"text\""))
        }
        "codex" => has("\"user_message\"") || has("\"agent_message\"") || has("\"item_completed\""),
        "agy" => has("\"USER_INPUT\"") || has("\"PLANNER_RESPONSE\""),
        _ => false,
    }
}

fn range(file: &mut File, from: u64, length: u64) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The bytes just before `offset`, which tell an appended log from one that was written again.
pub(super) fn tail(file: &mut File, offset: u64) -> io::Result<Vec<u8>> {
    let from = offset.saturating_sub(64);
    range(file, from, offset - from)
}

/// The messages of the whole lines from `offset`, and where the next block starts. A half-written line waits.
pub(super) fn block(
    file: &mut File,
    agent: &str,
    offset: u64,
    size: u64,
) -> io::Result<(Vec<Turn>, u64)> {
    let mut length = BLOCK;
    let (bytes, end) = loop {
        let bytes = range(file, offset, length.min(size.saturating_sub(offset)))?;
        if let Some(last) = bytes.iter().rposition(|b| *b == b'\n') {
            break (bytes, last + 1);
        }
        if offset + length >= size {
            return Ok((Vec::new(), offset));
        }
        if length >= LINE_MAX {
            return Ok((Vec::new(), offset + bytes.len() as u64));
        }
        length *= 2;
    };
    let text = String::from_utf8_lossy(&bytes[..end]);
    let kept: Vec<&str> = text.lines().filter(|line| worth(agent, line)).collect();
    let mut turns = dawsha_chat::transcript::parse(agent, &kept.join("\n"));
    turns.retain(|turn| {
        matches!(turn.role.as_str(), "user" | "assistant")
            && !turn.text.trim().is_empty()
            && !turn.text.starts_with("[Dawsha relay]")
    });
    Ok((turns, offset + end as u64))
}
