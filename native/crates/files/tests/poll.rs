use dawsha_files::start_poll_loop;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[test]
fn runs_now_then_on_each_delay_until_dropped() {
    let runs = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&runs);
    let logged = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&logged);
    let poll = start_poll_loop(
        move || {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(())
        },
        20,
        || true,
        Arc::new(move |line: &str| sink.lock().expect("lock").push(line.to_string())),
        true,
    );
    thread::sleep(Duration::from_millis(200));
    drop(poll);
    let seen = runs.load(Ordering::SeqCst);
    assert!(seen >= 3, "ran {seen} times");
    thread::sleep(Duration::from_millis(150));
    assert_eq!(
        runs.load(Ordering::SeqCst),
        seen,
        "no runs after the loop is dropped"
    );
    assert!(logged.lock().expect("lock").is_empty());
}

#[test]
fn a_failed_run_is_logged_and_the_loop_goes_on() {
    let runs = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&runs);
    let logged = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&logged);
    let poll = start_poll_loop(
        move || {
            counter.fetch_add(1, Ordering::SeqCst);
            Err("disk busy".to_string())
        },
        20,
        || true,
        Arc::new(move |line: &str| sink.lock().expect("lock").push(line.to_string())),
        true,
    );
    thread::sleep(Duration::from_millis(150));
    drop(poll);
    assert!(runs.load(Ordering::SeqCst) >= 2);
    let lines = logged.lock().expect("lock");
    assert!(lines
        .iter()
        .all(|line| line == "Watcher poll failed: disk busy"));
    assert!(!lines.is_empty());
}
