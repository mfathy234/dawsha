//! One-off reads of a session's In this chat inventory, outside the window's own reader.

use super::chat_reader::ChatReader;
use dawsha_agents::inventory::{ChatInventory, CommandWindow, GeneratedFile, SessionCommit};
use dawsha_sessions::SessionHomes;
use std::time::Instant;

/// The most passes over a long log for one answer.
const PASSES: usize = 16;

/// Reads only a focused Claude or Codex transcript inside that agent's canonical log folder.
pub fn read_inventory(
    homes: Option<&SessionHomes>,
    agent_name: &str,
    session_id: &str,
    folder: &str,
) -> Result<ChatInventory, String> {
    match homes {
        Some(homes) => {
            let mut reader = ChatReader::default();
            let mut read =
                || reader.inventory(homes, agent_name, session_id, folder, Instant::now());
            let mut found = read()?;
            for _ in 1..PASSES {
                if !found.truncated {
                    break;
                }
                found = read()?;
            }
            Ok(found)
        }
        None => Ok(ChatInventory::default()),
    }
}

/// Reads session-attributed committed and uncommitted files from the session's Git repositories.
pub fn read_git_files(
    folder: &str,
    windows: &[CommandWindow],
    commits: &[SessionCommit],
) -> Vec<GeneratedFile> {
    super::git_inventory::generated_files(folder, windows, commits)
}
