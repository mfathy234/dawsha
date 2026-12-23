//! Keeps the logs being read between refreshes, so each refresh parses only what a log gained. The newest few are kept.

use crate::chat::TRANSCRIPT_MAX_BYTES;
use crate::chat_compose::{LoggedAsk, Work};
use crate::chat_log::PlanLine;
use dawsha_chat::follow::Follower;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Logs kept at once, as the released chat keeps them.
const KEEP: usize = 8;

/// What the end of a log says about the session now.
#[derive(Debug, Clone, Default)]
pub(crate) struct Ending {
    pub plan: Vec<PlanLine>,
    pub ask: Option<LoggedAsk>,
    pub background: Vec<Work>,
}

pub(crate) struct Kept {
    pub follower: Follower,
    pub ending: Option<Ending>,
}

type Entry = ((PathBuf, String), Arc<Mutex<Kept>>);

/// The kept reading of one log, newest used last.
fn entry(agent: &str, folder: &str, path: &Path) -> Arc<Mutex<Kept>> {
    static LOGS: OnceLock<Mutex<Vec<Entry>>> = OnceLock::new();
    let mut logs = LOGS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let key = (path.to_path_buf(), folder.to_string());
    let found = logs.iter().position(|(held, _)| *held == key);
    let kept = match found {
        Some(place) => logs.remove(place).1,
        None => Arc::new(Mutex::new(Kept {
            follower: Follower::new(agent, folder, path, TRANSCRIPT_MAX_BYTES),
            ending: None,
        })),
    };
    logs.push((key, kept.clone()));
    if logs.len() > KEEP {
        logs.remove(0);
    }
    kept
}

/// Brings the reading of a log up to date and hands it to `with`. A log that cannot be opened just now (locked by its
/// writer) shows what was read before and is tried again on the next refresh.
pub(crate) fn read<T>(
    agent: &str,
    folder: &str,
    path: &Path,
    with: impl FnOnce(&mut Kept, bool) -> T,
) -> io::Result<T> {
    let kept = entry(agent, folder, path);
    let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
    let changed = match kept.follower.refresh() {
        Ok(changed) => changed,
        Err(_) if !kept.follower.turns().is_empty() => false,
        Err(error) => return Err(error),
    };
    Ok(with(&mut kept, changed))
}
