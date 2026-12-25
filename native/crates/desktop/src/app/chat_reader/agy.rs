//! The inventory of an Antigravity session: its log alone, read piece by piece. It has no helper or worker logs.

use super::{tail, ChatReader};
use dawsha_agents::inventory::{ChatInventory, InventoryAgent, InventoryParser};
use dawsha_sessions::timeline::log_locator;
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use std::path::PathBuf;
use std::time::Instant;

/// The logs read so far, with where each was read up to.
#[derive(Debug, Default)]
pub(super) struct AgyCache {
    logs: Vec<(PathBuf, Option<tail::Cursor>, InventoryParser)>,
}

const LOGS_MAX: usize = 16;

impl ChatReader {
    pub(super) fn agy_inventory(
        &mut self,
        homes: &SessionHomes,
        session_id: &str,
        folder: &str,
        now: Instant,
    ) -> Result<ChatInventory, String> {
        let request = LogRequest {
            agent: LogAgent::Agy,
            session_id: Some(session_id.to_string()),
            folder: folder.to_string(),
            version: None,
        };
        let Some(path) = log_locator(homes.clone())(&request) else {
            return Ok(ChatInventory::default());
        };
        let (Ok(root), Ok(path)) = (
            std::fs::canonicalize(&homes.agy),
            std::fs::canonicalize(path),
        ) else {
            return Err("The session log could not be resolved.".to_string());
        };
        if !path.starts_with(root) {
            return Err("The session log is outside its agent folder.".to_string());
        }
        let logs = &mut self.antigravity.logs;
        let held = logs.iter().position(|(held, _, _)| *held == path);
        let (_, mut cursor, mut parser) = match held {
            Some(place) => logs.remove(place),
            None => (
                path.clone(),
                None,
                InventoryParser::new(InventoryAgent::Agy),
            ),
        };
        let mut budget = tail::READ_BUDGET;
        let behind = loop {
            let delta = tail::read_delta(&path, &mut cursor, true)?;
            if delta.reset {
                parser = InventoryParser::new(InventoryAgent::Agy);
            }
            parser.feed(&delta.text);
            budget = budget.saturating_sub(delta.used);
            if !delta.more || budget == 0 {
                break delta.more;
            }
        };
        let mut inventory = parser.snapshot();
        // Antigravity keeps no log for a helper, so nothing says how one stands.
        inventory.helpers.clear();
        inventory.log_found = true;
        inventory.truncated = behind;
        logs.push((path.clone(), cursor, parser));
        if logs.len() > LOGS_MAX {
            logs.remove(0);
        }
        self.resolve_pulls(&mut inventory, folder);
        inventory.generated_files = self.git_files(&path, folder, &inventory, now);
        inventory.files = dawsha_agents::inventory::merge_git_changes(
            &inventory.files,
            &inventory.generated_files,
        );
        Ok(inventory)
    }
}
