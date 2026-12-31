//! Two agents, one file: what was found, what the person put away, and the thread that looks.

use crate::clash_scan::Scanner;
use dawsha_sessions::SessionHomes;
use dawsha_timeline::clash::Quiet;
use dawsha_timeline::clash_rows::Row;
use dawsha_timeline::log_tail::LogRequest;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(4);

/// A session whose log is read.
pub struct Ask {
    pub session: u64,
    pub request: LogRequest,
}

/// One session's change to a shared file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Side {
    pub session: u64,
    pub rows: Vec<Row>,
}

/// Two sessions that changed one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub key: String,
    /// The path from the session's folder.
    pub shown: String,
    pub sides: [Side; 2],
    /// Lines both touched; empty when they work apart or the lines are not known.
    pub shared: BTreeSet<usize>,
    pub known: bool,
    pub stamp: i64,
}

impl Found {
    pub fn has(&self, session: u64) -> bool {
        self.sides.iter().any(|side| side.session == session)
    }

    /// The side of `session`, then the other one.
    pub fn from(&self, session: u64) -> Option<(&Side, &Side)> {
        let [a, b] = &self.sides;
        if a.session == session {
            Some((a, b))
        } else if b.session == session {
            Some((b, a))
        } else {
            None
        }
    }
}

/// The dialog that shows both changes.
#[derive(Debug, Clone)]
pub struct Open {
    pub key: String,
    /// The pane it was opened from, and the other session.
    pub from: u64,
    pub other: u64,
}

struct Worker {
    asks: Sender<Vec<Ask>>,
    found: Receiver<Vec<Found>>,
}

#[derive(Default)]
pub struct Clashes {
    pub found: Vec<Found>,
    pub open: Option<Open>,
    /// Why the message could not be sent.
    pub note: Option<String>,
    /// Files put away, until they are shown again.
    quiet: HashMap<String, Quiet>,
    /// File and the session that was asked to wait.
    waiting: HashSet<(String, u64)>,
    worker: Option<Worker>,
    busy: bool,
    asked: Option<Instant>,
}

/// Today as a day number, by this PC's clock.
pub fn today() -> i64 {
    use chrono::Datelike;
    i64::from(chrono::Local::now().date_naive().num_days_from_ce())
}

impl Clashes {
    pub fn due(&self, now: Instant) -> bool {
        !self.busy
            && self
                .asked
                .is_none_or(|at| now.saturating_duration_since(at) >= EVERY)
    }

    /// Hands the open sessions to the thread, starting it the first time.
    pub fn ask(
        &mut self,
        homes: &SessionHomes,
        asks: Vec<Ask>,
        now: Instant,
    ) -> Result<(), String> {
        self.asked = Some(now);
        if self.worker.is_none() {
            self.worker = Some(spawn(homes.clone())?);
        }
        let sent = self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.asks.send(asks).is_ok());
        if sent {
            self.busy = true;
        } else {
            self.worker = None;
        }
        Ok(())
    }

    /// Takes in what the thread has answered.
    pub fn receive(&mut self) {
        let Some(worker) = &self.worker else {
            return;
        };
        if let Some(found) = worker.found.try_iter().last() {
            self.busy = false;
            self.set(found);
        }
    }

    /// Replaces what was found, dropping what no longer has anything to say.
    pub fn set(&mut self, found: Vec<Found>) {
        self.found = found;
        let found = &self.found;
        self.waiting
            .retain(|(key, session)| found.iter().any(|f| f.key == *key && f.has(*session)));
        if let Some(open) = &self.open {
            let there = found
                .iter()
                .any(|f| f.key == open.key && f.has(open.from) && f.has(open.other));
            if !there {
                self.open = None;
            }
        }
    }

    pub fn clear(&mut self) {
        self.set(Vec::new());
    }

    pub fn hidden(&self, found: &Found) -> bool {
        self.quiet
            .get(&found.key)
            .is_some_and(|quiet| quiet.hides(today(), found.stamp))
    }

    /// The first warning of a session's pane: shared lines come first.
    pub fn of(&self, session: u64) -> Option<&Found> {
        self.found
            .iter()
            .find(|found| found.has(session) && !self.hidden(found))
    }

    /// The warning the dialog is about.
    pub fn opened(&self) -> Option<(&Open, &Found)> {
        let open = self.open.as_ref()?;
        let found = self
            .found
            .iter()
            .find(|f| f.key == open.key && f.has(open.from) && f.has(open.other))?;
        Some((open, found))
    }

    pub fn waits(&self, key: &str, session: u64) -> bool {
        self.waiting.contains(&(key.to_string(), session))
    }

    pub fn asked_to_wait(&mut self, key: &str, session: u64) {
        self.waiting.insert((key.to_string(), session));
    }

    pub fn put_away(&mut self, key: &str) {
        let stamp = self
            .found
            .iter()
            .filter(|found| found.key == key)
            .map(|found| found.stamp)
            .max()
            .unwrap_or(0);
        let quiet = Quiet {
            day: today(),
            stamp,
        };
        self.quiet.insert(key.to_string(), quiet);
    }

    pub fn show_again(&mut self, key: &str) {
        self.quiet.remove(key);
        self.waiting.retain(|(file, _)| file != key);
    }
}

fn spawn(homes: SessionHomes) -> Result<Worker, String> {
    let (asks, take) = channel::<Vec<Ask>>();
    let (give, found) = channel();
    std::thread::Builder::new()
        .name("shared-file".to_string())
        .spawn(move || {
            let mut scanner = Scanner::new(homes);
            while let Ok(asks) = take.recv() {
                let now = chrono::Utc::now().timestamp_millis();
                if give.send(scanner.scan(&asks, now)).is_err() {
                    break;
                }
            }
        })
        .map_err(|error| format!("Could not watch for shared files: {error}"))?;
    Ok(Worker { asks, found })
}
