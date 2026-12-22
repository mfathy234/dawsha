//! One-off reads of a session's In this chat inventory, outside the window's own reader.

use super::chat_reader::ChatReader;
use dawsha_agents::inventory::{ChatInventory, CommandWindow, GeneratedFile, SessionCommit};
use dawsha_sessions::SessionHomes;

/// Reads only a focused Claude or Codex transcript inside that agent's canonical log folder.
pub fn read_inventory(
    homes: Option<&SessionHomes>,
    agent_name: &str,
    session_id: &str,
    folder: &str,
) -> Result<ChatInventory, String> {
    match homes {
        Some(homes) => ChatReader::default().inventory(
            homes,
            agent_name,
            session_id,
            folder,
            std::time::Instant::now(),
        ),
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
