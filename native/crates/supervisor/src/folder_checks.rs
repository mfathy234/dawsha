//! Looks at the folders terminals report on worker threads, so a slow drive never stops the
//! supervisor's loop. Each session has at most one look running; the newest report waits behind it.

use dawsha_core::ids::SessionId;
use dawsha_core::local_path::is_local;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

/// Resolves a reported folder, or returns None when it must not be used.
pub type Checker = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// The folder checks of all sessions.
pub struct FolderChecks {
    checker: Checker,
    sender: Sender<(SessionId, Option<String>)>,
    answers: Receiver<(SessionId, Option<String>)>,
    /// The sessions with a check running, each with the report waiting behind it.
    waiting: BTreeMap<SessionId, Option<String>>,
}

impl FolderChecks {
    /// Uses `checker` for every look.
    pub fn new(checker: Checker) -> Self {
        let (sender, answers) = mpsc::channel();
        Self {
            checker,
            sender,
            answers,
            waiting: BTreeMap::new(),
        }
    }

    /// Asks about the folder a session reported. A network or device path is dropped here.
    pub fn request(&mut self, session: SessionId, folder: String) {
        if !is_local(Path::new(&folder)) {
            return;
        }
        match self.waiting.get_mut(&session) {
            Some(next) => *next = Some(folder),
            None => self.start(session, folder),
        }
    }

    /// The folders found since the last call, without waiting for any.
    pub fn answers(&mut self) -> Vec<(SessionId, String)> {
        let mut found = Vec::new();
        while let Ok((session, folder)) = self.answers.try_recv() {
            let Some(next) = self.waiting.remove(&session) else {
                continue;
            };
            found.extend(folder.map(|folder| (session, folder)));
            if let Some(next) = next {
                self.start(session, next);
            }
        }
        found
    }

    /// Drops a session that ended; its running look is ignored when it answers.
    pub fn forget(&mut self, session: SessionId) {
        self.waiting.remove(&session);
    }

    fn start(&mut self, session: SessionId, folder: String) {
        let (checker, sender) = (self.checker.clone(), self.sender.clone());
        let started = std::thread::Builder::new()
            .name("folder-check".into())
            .spawn(move || {
                // The supervisor may have gone; then nobody wants the answer.
                let _ = sender.send((session, checker(&folder)));
            });
        match started {
            Ok(_) => {
                self.waiting.insert(session, None);
            }
            Err(error) => crate::paths::log(&format!("could not check a folder: {error}")),
        }
    }
}
