//! The state of one log read piece by piece: the turns kept so far and what the next records need. Only the newest turns
//! and pictures are kept, so memory does not grow with the length of the log.

use crate::{agy, claude, codex, Turn};
use serde_json::Value;

/// Turns kept; older ones go, [`TRIM_SLACK`] at a time.
const TURNS_KEEP: usize = 3_000;
const TRIM_SLACK: usize = 500;
/// Encoded picture bytes kept, newest first.
const IMAGE_BYTES_KEEP: usize = 48 * 1024 * 1024;
/// A handover message is never dropped: the chat counts them to find each agent's part of its log.
const HANDOVER_MARK: &str = "[Dawsha relay]";
/// The line a reader of a long log puts where it left out the middle.
pub(crate) const CUT_MARK: &str = r#"{"dawshaLogCut":true}"#;

#[derive(Debug, Default)]
pub(crate) struct LogReader {
    agent: String,
    /// The session's folder; a `cd` into it is noise in a command row.
    pub(crate) folder: String,
    turns: Vec<Turn>,
    /// Numbers the rows the log gives no id.
    pub(crate) rows: u64,
    pub(crate) codex: codex::State,
    pub(crate) agy: agy::State,
    /// The log is a helper's own: its records are all marked as a side chain, and its calls keep the tool's name.
    pub(crate) helper: bool,
}

impl LogReader {
    pub(crate) fn new(agent: &str, folder: &str) -> Self {
        Self {
            agent: agent.to_string(),
            folder: folder.to_string(),
            ..Self::default()
        }
    }

    pub(crate) fn turns(&self) -> &[Turn] {
        &self.turns
    }

    pub(crate) fn turns_mut(&mut self) -> &mut [Turn] {
        &mut self.turns
    }

    /// Reads complete lines; a damaged or half-written record is skipped.
    pub(crate) fn feed(&mut self, text: &str) {
        let mut turns = std::mem::take(&mut self.turns);
        for line in text.lines().filter(|line| line.starts_with('{')) {
            if line == CUT_MARK {
                crate::transcript::notice(&mut turns, crate::transcript::SHORTENED, String::new());
                continue;
            }
            let Ok(record) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            match self.agent.as_str() {
                "claude" => claude::record(self, &record, &mut turns),
                "codex" => codex::record(self, &record, &mut turns),
                "agy" => agy::record(self, &record, &mut turns),
                _ => {}
            }
            trim(&mut turns);
        }
        drop_old_pictures(&mut turns);
        self.turns = turns;
    }
}

fn trim(turns: &mut Vec<Turn>) {
    if turns.len() <= TURNS_KEEP + TRIM_SLACK {
        return;
    }
    let cut = turns.len() - TURNS_KEEP;
    let mut place = 0;
    turns.retain(|turn| {
        place += 1;
        place > cut || (turn.role == "user" && turn.text.starts_with(HANDOVER_MARK))
    });
}

pub(crate) fn drop_old_pictures(turns: &mut [Turn]) {
    let mut kept = 0_usize;
    for turn in turns.iter_mut().rev() {
        let size: usize = turn.image_data.iter().map(|bytes| bytes.len()).sum();
        if size == 0 {
            continue;
        }
        kept = kept.saturating_add(size);
        if kept > IMAGE_BYTES_KEEP {
            turn.image_data.clear();
            turn.image_errors.push("Image not available".into());
        }
    }
}
