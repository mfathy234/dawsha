//! The chat index's work off the window's thread: keeping it up to date on a low-priority thread of its own, deleting
//! it when search is turned off, and answering a search.

use dawsha_sessions::search::{self, Filter, Found, Limits, Line, Refresh};
use dawsha_sessions::{Project, SessionHomes};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// Messages shown around a match in the preview, and when it is read in full.
const AROUND: (i64, i64) = (0, 1);
const IN_FULL: (i64, i64) = (6, 20);
/// Results listed.
pub const SHOWN: usize = 50;

/// What the window keeps about the index.
#[derive(Debug, Default)]
pub struct ChatSearch {
    /// Where the index is kept; None reads and writes nothing.
    pub folder: Option<PathBuf>,
    /// Set while a refresh runs; setting it true asks the refresh to stop.
    stop: Option<Arc<AtomicBool>>,
    /// The first refresh after the window opened has been asked for.
    pub(crate) started: Option<Instant>,
    pub(crate) first_done: bool,
}

impl ChatSearch {
    /// The stop flag of a new refresh, or None while one already runs or there is nowhere to keep it.
    pub fn begin(&mut self) -> Option<(PathBuf, Arc<AtomicBool>)> {
        let folder = self.folder.clone()?;
        if self.stop.is_some() {
            return None;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(Arc::clone(&stop));
        Some((folder, stop))
    }

    /// The refresh ended.
    pub fn finished(&mut self) {
        self.stop = None;
    }

    pub fn running(&self) -> bool {
        self.stop.is_some()
    }

    /// Asks a running refresh to stop.
    pub fn cancel(&self) {
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

fn words(error: search::Error) -> String {
    format!("The chat index could not be read: {error}")
}

/// Brings the index up to date on a thread that stays out of the way, and answers when it ends.
pub async fn refresh(
    folder: PathBuf,
    projects: Vec<Project>,
    homes: SessionHomes,
    stop: Arc<AtomicBool>,
) -> Result<Refresh, String> {
    let (done, answer) = tokio::sync::oneshot::channel();
    let started = std::thread::Builder::new()
        .name("chat-index".into())
        .spawn(move || {
            dawsha_winsafe::process_cost::background_thread();
            let result = search::open(&folder).and_then(|db| {
                search::refresh(
                    &db,
                    &projects,
                    &homes,
                    Limits::default(),
                    &crate::ask_mask::mask_secrets,
                    &stop,
                )
            });
            // The window has closed when nobody waits.
            let _ = done.send(result.map_err(words));
        });
    started.map_err(|error| format!("Chat search could not start: {error}"))?;
    answer
        .await
        .unwrap_or_else(|_| Err("The chat index stopped unexpectedly.".into()))
}

/// The chats that match.
pub fn find(folder: &Path, query: &str, filter: &Filter) -> Result<Found, String> {
    search::open(folder)
        .and_then(|db| search::search(&db, query, filter, SHOWN))
        .map_err(words)
}

/// The messages around a match, or many of them when the chat is read.
pub fn around(folder: &Path, path: &str, seq: i64, full: bool) -> Result<Vec<Line>, String> {
    let (before, after) = if full { IN_FULL } else { AROUND };
    search::open(folder)
        .and_then(|db| search::context(&db, path, seq, before, after))
        .map_err(words)
}
