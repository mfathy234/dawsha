use crate::support::{temp_folder, write};
use dawsha_files::{normalize_folder, watch_project, WatchRegistry, MAX_PENDING};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(10);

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
