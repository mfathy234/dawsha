mod common;

use common::{temp_folder, write};
use dawsha_files::{
    next_delay, normalize_folder, watch_project, WatchRegistry, HIDDEN_POLL_MS, MAX_PENDING,
};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(10);

fn collected(rx: &mpsc::Receiver<Vec<String>>) -> Vec<String> {
    let mut seen = Vec::new();
    while let Ok(batch) = rx.recv_timeout(Duration::from_millis(1200)) {
        seen.extend(batch);
    }
    seen
}

#[test]
fn reports_a_settled_batch_of_changed_paths() {
    let root = temp_folder("watch-batch");
    let (tx, rx) = mpsc::channel();
    let _watch = watch_project(
        &root,
        Box::new(move |paths| {
            let _ = tx.send(paths);
        }),
        Duration::from_millis(200),
        Box::new(|_| {}),
        MAX_PENDING,
    );
    write(&root, "new.txt", "hello");
    let first = rx.recv_timeout(WAIT).expect("a batch should arrive");
    assert!(
        first.iter().any(|path| path.ends_with("new.txt")),
        "{first:?}"
    );
}

#[test]
fn leaves_git_and_dependency_folders_out_of_the_batches() {
    let root = temp_folder("watch-ignored");
    let (tx, rx) = mpsc::channel();
    let _watch = watch_project(
        &root,
        Box::new(move |paths| {
            let _ = tx.send(paths);
        }),
        Duration::from_millis(200),
        Box::new(|_| {}),
        MAX_PENDING,
    );
    write(&root, "node_modules/pkg/index.js", "x");
    write(&root, "visible.txt", "y");
    let seen = collected(&rx);
    assert!(
        seen.iter().any(|path| path.ends_with("visible.txt")),
        "{seen:?}"
    );
    assert!(
        seen.iter().all(|path| !path.contains("node_modules")),
        "{seen:?}"
    );
}

#[test]
fn a_folder_that_cannot_be_watched_reports_at_once() {
    let missing =
        std::env::temp_dir().join(format!("dawsha-files-watch-missing-{}", std::process::id()));
    let errors = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&errors);
    let _watch = watch_project(
        &missing,
        Box::new(|_| {}),
        Duration::from_millis(100),
        Box::new(move |message| {
            sink.lock().expect("lock").push(message);
        }),
        MAX_PENDING,
    );
    assert_eq!(errors.lock().expect("lock").len(), 1);
}

#[test]
fn a_full_batch_is_reported_as_empty_which_means_refresh_everything() {
    let root = temp_folder("watch-overflow");
    let (tx, rx) = mpsc::channel();
    let _watch = watch_project(
        &root,
        Box::new(move |paths| {
            let _ = tx.send(paths);
        }),
        Duration::from_millis(400),
        Box::new(|_| {}),
        1,
    );
    write(&root, "one.txt", "1");
    write(&root, "two.txt", "2");
    write(&root, "three.txt", "3");
    let first = rx.recv_timeout(WAIT).expect("a batch should arrive");
    assert!(first.is_empty(), "{first:?}");
}

#[test]
fn registry_shares_one_watch_per_folder_and_stops_with_the_last_caller() {
    let root = temp_folder("watch-registry");
    let (tx, rx) = mpsc::channel::<(String, Vec<String>)>();
    let registry = WatchRegistry::new(
        Arc::new(move |key, paths| {
            let _ = tx.send((key.to_string(), paths));
        }),
        Arc::new(|_| {}),
        Arc::new(|_| {}),
    );
    let folder = root.to_string_lossy().into_owned();
    registry.watch(&folder);
    registry.watch(&folder);
    registry.unwatch(&folder);
    write(&root, "first.txt", "1");
    let (key, paths) = rx
        .recv_timeout(WAIT)
        .expect("the remaining caller still gets batches");
    assert_eq!(key, normalize_folder(&folder));
    assert!(paths.iter().any(|path| path.ends_with("first.txt")));
    registry.unwatch(&folder);
    registry.unwatch(&folder);
    registry.close_all();
}

#[test]
fn registry_logs_and_forgets_a_folder_it_cannot_watch() {
    let missing = std::env::temp_dir().join(format!(
        "dawsha-files-registry-missing-{}",
        std::process::id()
    ));
    let logged = Arc::new(Mutex::new(Vec::new()));
    let failed = Arc::new(Mutex::new(Vec::new()));
    let log_sink = Arc::clone(&logged);
    let failed_sink = Arc::clone(&failed);
    let registry = WatchRegistry::new(
        Arc::new(|_, _| {}),
        Arc::new(move |line| log_sink.lock().expect("lock").push(line.to_string())),
        Arc::new(move |key| failed_sink.lock().expect("lock").push(key.to_string())),
    );
    let folder = missing.to_string_lossy().into_owned();
    registry.watch(&folder);
    registry.watch(&folder);
    assert_eq!(
        logged.lock().expect("lock").len(),
        2,
        "each attempt is logged"
    );
    assert_eq!(
        failed.lock().expect("lock").len(),
        2,
        "each failed start is reported as failed"
    );
}

#[test]
fn folder_keys_are_normalized_for_windows_comparisons() {
    assert_eq!(normalize_folder("C:\\Work\\Project\\"), "c:/work/project");
    assert_eq!(normalize_folder("/home/me/project/"), "/home/me/project");
    assert_eq!(normalize_folder("/"), "/");
    assert_eq!(normalize_folder("//Server/Share/Dir"), "//server/share/dir");
}

#[test]
fn poll_delay_slows_down_while_hidden() {
    assert_eq!(next_delay(1000, true), 1000);
    assert_eq!(next_delay(1000, false), HIDDEN_POLL_MS);
    assert_eq!(next_delay(20_000, false), 20_000);
}
