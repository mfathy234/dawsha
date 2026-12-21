//! Watches a project folder and reports the changed relative paths in one batch once changes settle.

use crate::folder_key::normalize_folder;
use dawsha_git::real_path;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// How long changes must settle before a batch is reported.
pub const DEBOUNCE: Duration = Duration::from_millis(300);
/// The most paths one batch carries; a bigger one is reported as an empty batch, which means "refresh everything".
pub const MAX_PENDING: usize = 1000;
const IGNORED: [&str; 2] = [".git", "node_modules"];

/// Called with each settled batch of changed paths (forward slashes, relative to the folder).
pub type ChangeFn = Box<dyn FnMut(Vec<String>) + Send>;
/// Called once when the watcher fails; the watch is closed after it.
pub type ErrorFn = Box<dyn FnOnce(String) + Send>;

enum Signal {
    Changed(Vec<String>),
    Failed(String),
    Stop,
}

/// A running watch of one folder. Dropping it stops the watcher.
#[derive(Debug)]
pub struct ProjectWatch {
    stop: Sender<Signal>,
}

impl Drop for ProjectWatch {
    fn drop(&mut self) {
        let _ = self.stop.send(Signal::Stop);
    }
}

fn ignored(rel: &str) -> bool {
    rel.split(['\\', '/']).any(|part| IGNORED.contains(&part))
}

fn relative_to(path: &Path, bases: &[PathBuf]) -> Option<String> {
    let rel = bases.iter().find_map(|base| path.strip_prefix(base).ok())?;
    let text = rel.to_string_lossy().replace('\\', "/");
    (!text.is_empty() && !ignored(&text)).then_some(text)
}

fn report(slot: &Mutex<Option<ErrorFn>>, message: String) {
    let taken = slot.lock().ok().and_then(|mut guard| guard.take());
    if let Some(on_error) = taken {
        on_error(message);
    }
}

/// Starts watching `folder`. A watcher that cannot start reports through `on_error` at once and gives back a watch that does nothing.
pub fn watch_project(
    folder: &Path,
    on_change: ChangeFn,
    debounce: Duration,
    on_error: ErrorFn,
    max_pending: usize,
) -> ProjectWatch {
    let (tx, rx) = mpsc::channel::<Signal>();
    let bases: Vec<PathBuf> = [Some(folder.to_path_buf()), real_path(folder)]
        .into_iter()
        .flatten()
        .collect();
    let event_tx = tx.clone();
    let handler = move |result: notify::Result<notify::Event>| match result {
        Ok(event) => {
            let rels: Vec<String> = event
                .paths
                .iter()
                .filter_map(|path| relative_to(path, &bases))
                .collect();
            if !rels.is_empty() {
                let _ = event_tx.send(Signal::Changed(rels));
            }
        }
        Err(error) => {
            let _ = event_tx.send(Signal::Failed(error.to_string()));
        }
    };
    let slot = Arc::new(Mutex::new(Some(on_error)));
    let started =
        notify::recommended_watcher(handler).and_then(|mut watcher: RecommendedWatcher| {
            watcher.watch(folder, RecursiveMode::Recursive)?;
            Ok(watcher)
        });
    match started {
        Ok(watcher) => {
            let worker_slot = Arc::clone(&slot);
            let spawned = thread::Builder::new()
                .name("files-watch".into())
                .spawn(move || {
                    run_worker(rx, watcher, on_change, debounce, max_pending, worker_slot);
                });
            if let Err(error) = spawned {
                report(&slot, error.to_string());
            }
        }
        Err(error) => report(&slot, error.to_string()),
    }
    ProjectWatch { stop: tx }
}

struct Batch {
    pending: BTreeSet<String>,
    overflow: bool,
}

impl Batch {
    fn add(&mut self, rel: String, max_pending: usize) {
        if self.pending.len() >= max_pending {
            self.overflow = true;
        } else {
            self.pending.insert(rel);
        }
    }

    fn take(&mut self) -> Vec<String> {
        let paths = if self.overflow {
            Vec::new()
        } else {
            self.pending.iter().cloned().collect()
        };
        self.pending.clear();
        self.overflow = false;
        paths
    }
}

fn run_worker(
    rx: Receiver<Signal>,
    watcher: RecommendedWatcher,
    mut on_change: ChangeFn,
    debounce: Duration,
    max_pending: usize,
    slot: Arc<Mutex<Option<ErrorFn>>>,
) {
    let mut batch = Batch {
        pending: BTreeSet::new(),
        overflow: false,
    };
    let mut deadline: Option<Instant> = None;
    loop {
        let received = match deadline {
            Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match received {
            Ok(Signal::Changed(rels)) => {
                for rel in rels {
                    batch.add(rel, max_pending);
                }
                deadline = Some(Instant::now() + debounce);
            }
            Ok(Signal::Failed(message)) => {
                report(&slot, message);
                break;
            }
            Ok(Signal::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                deadline = None;
                on_change(batch.take());
            }
        }
    }
    drop(watcher);
}

// Reports a settled batch of one folder: its key and the changed paths.
pub type EmitFn = Arc<dyn Fn(&str, Vec<String>) + Send + Sync>;
/// Reports a line of registry diagnostics.
pub type LogFn = Arc<dyn Fn(&str) + Send + Sync>;

/// One watcher per folder, shared by every caller; it closes when the last caller unwatches.
/// Folders are keyed, and reported to `emit`, in their normalized form.
pub struct WatchRegistry {
    entries: Arc<Mutex<HashMap<String, Entry>>>,
    emit: EmitFn,
    log: LogFn,
    on_failed: Arc<dyn Fn(&str) + Send + Sync>,
}

struct Entry {
    count: usize,
    _watch: ProjectWatch,
}

impl WatchRegistry {
    /// A registry that reports batches through `emit`, failures through `log`, and calls `on_failed` with the key of a watch that failed.
    pub fn new(
        emit: EmitFn,
        log: Arc<dyn Fn(&str) + Send + Sync>,
        on_failed: Arc<dyn Fn(&str) + Send + Sync>,
    ) -> Self {
        Self {
            entries: Arc::new(Mutex::new(HashMap::new())),
            emit,
            log,
            on_failed,
        }
    }

    /// Adds one caller to the watch of `folder`, starting the watch when it is the first.
    pub fn watch(&self, folder: &str) {
        let key = normalize_folder(folder);
        if let Ok(mut entries) = self.entries.lock() {
            if let Some(entry) = entries.get_mut(&key) {
                entry.count += 1;
                return;
            }
        }
        let failed = Arc::new(AtomicBool::new(false));
        let watch = self.start(folder, &key, Arc::clone(&failed));
        if let Ok(mut entries) = self.entries.lock() {
            if !failed.load(Ordering::SeqCst) {
                entries.insert(
                    key,
                    Entry {
                        count: 1,
                        _watch: watch,
                    },
                );
            }
        }
    }

    fn start(&self, folder: &str, key: &str, failed: Arc<AtomicBool>) -> ProjectWatch {
        let emit = Arc::clone(&self.emit);
        let owned_key = key.to_string();
        let on_change: ChangeFn = Box::new(move |paths| emit(&owned_key, paths));
        let entries = Arc::clone(&self.entries);
        let log = Arc::clone(&self.log);
        let on_failed = Arc::clone(&self.on_failed);
        let failed_key = key.to_string();
        let folder_text = folder.to_string();
        let on_error: ErrorFn = Box::new(move |message| {
            failed.store(true, Ordering::SeqCst);
            if let Ok(mut map) = entries.lock() {
                map.remove(&failed_key);
            }
            log(&format!(
                "[files] watcher for {folder_text} failed: {message}"
            ));
            on_failed(&failed_key);
        });
        watch_project(
            Path::new(folder),
            on_change,
            DEBOUNCE,
            on_error,
            MAX_PENDING,
        )
    }

    /// Removes one caller from the watch of `folder`; the watch stops when no caller is left.
    pub fn unwatch(&self, folder: &str) {
        let key = normalize_folder(folder);
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        let Some(entry) = entries.get_mut(&key) else {
            return;
        };
        entry.count = entry.count.saturating_sub(1);
        if entry.count == 0 {
            entries.remove(&key);
        }
    }

    /// Stops every watch.
    pub fn close_all(&self) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.clear();
        }
    }
}
