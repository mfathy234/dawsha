use dawsha_turns::checks::{CheckRunUpdate, CheckStatus};
use dawsha_turns::runner::{Launch, PlannedCheck, Publish, TurnChecksRunner};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

fn planned(id: &str, launch: Result<Launch, String>) -> PlannedCheck {
    PlannedCheck {
        command_id: id.to_string(),
        display: format!("run {id}"),
        cwd: std::env::temp_dir(),
        launch,
    }
}

fn shell(line: &str) -> Result<Launch, String> {
    Ok(Launch::Shell {
        command: line.to_string(),
    })
}

const PASS_LINE: &str = "echo all good";

#[cfg(windows)]
fn fail_line() -> &'static str {
    "echo Tests  2 failed ^| 146 passed (148) & echo   FAIL a b & exit /b 1"
}
#[cfg(not(windows))]
fn fail_line() -> &'static str {
    "echo 'Tests  2 failed | 146 passed (148)'; echo '  FAIL a b'; exit 1"
}

#[cfg(windows)]
fn slow_line() -> &'static str {
    "ping -n 30 127.0.0.1 > nul"
}
#[cfg(not(windows))]
fn slow_line() -> &'static str {
    "sleep 30"
}

fn collector() -> (Publish, Arc<Mutex<Vec<CheckRunUpdate>>>) {
    let updates = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&updates);
    let publish: Publish = Arc::new(move |update| {
        if let Ok(mut list) = sink.lock() {
            list.push(update);
        }
    });
    (publish, updates)
}

fn wait_done(updates: &Arc<Mutex<Vec<CheckRunUpdate>>>) -> CheckRunUpdate {
    let started = Instant::now();
    loop {
        let last = updates.lock().ok().and_then(|list| list.last().cloned());
        if let Some(update) = last.filter(|update| update.done) {
            return update;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "run did not finish"
        );
        sleep(Duration::from_millis(20));
    }
}

#[test]
fn runs_checks_in_order_and_reports_each_result() {
    let (publish, updates) = collector();
    let runner = TurnChecksRunner::new(publish);
    let run_id = runner
        .start(
            "s1",
            vec![
                planned("lint", shell(PASS_LINE)),
                planned("test", shell(fail_line())),
            ],
        )
        .expect("start");
    assert!(run_id.starts_with("s1-"));
    let last = wait_done(&updates);
    assert_eq!(last.results[0].status, CheckStatus::Passed);
    assert_eq!(last.results[0].exit_code, Some(0));
    assert_eq!(last.results[1].status, CheckStatus::Failed);
    assert_eq!(last.results[1].exit_code, Some(1));
    assert_eq!(last.results[1].counts, "2 of 148 failed");
    assert!(last.results[1].excerpt.contains("FAIL a b"));
    let first = updates
        .lock()
        .expect("lock")
        .first()
        .cloned()
        .expect("first update");
    assert!(first
        .results
        .iter()
        .all(|r| r.status == CheckStatus::Queued));
}

#[test]
fn a_check_that_cannot_launch_is_reported_as_failed() {
    let (publish, updates) = collector();
    let runner = TurnChecksRunner::new(publish);
    runner
        .start(
            "s1",
            vec![planned("a", Err("npm is not installed".to_string()))],
        )
        .expect("start");
    let last = wait_done(&updates);
    assert_eq!(last.results[0].status, CheckStatus::Failed);
    assert_eq!(last.results[0].exit_code, None);
    assert!(last.results[0].output.contains("npm is not installed"));
}

#[test]
fn a_missing_program_is_reported_as_failed_without_panicking() {
    let (publish, updates) = collector();
    let runner = TurnChecksRunner::new(publish);
    let program = Launch::Program {
        file: "dawsha-no-such-program-xyz".to_string(),
        args: vec![],
    };
    runner
        .start("s1", vec![planned("a", Ok(program))])
        .expect("start");
    let last = wait_done(&updates);
    assert_eq!(last.results[0].status, CheckStatus::Failed);
    assert!(last.results[0].output.starts_with("Could not run"));
}

#[test]
fn refuses_a_run_with_nothing_to_run() {
    let runner = TurnChecksRunner::new(Arc::new(|_| {}));
    let err = runner.start("s1", vec![]).unwrap_err();
    assert!(err.starts_with("None of the chosen commands"));
}

#[test]
fn stopping_kills_the_running_check_and_starts_no_more() {
    let (publish, updates) = collector();
    let runner = TurnChecksRunner::new(publish);
    runner
        .start(
            "s1",
            vec![
                planned("slow", shell(slow_line())),
                planned("next", shell(PASS_LINE)),
            ],
        )
        .expect("start");
    sleep(Duration::from_millis(300));
    let before = updates.lock().expect("lock").len();
    runner.stop("s1");
    sleep(Duration::from_millis(500));
    assert_eq!(updates.lock().expect("lock").len(), before);
    let ran_next = updates.lock().expect("lock").iter().any(|u| {
        u.results
            .get(1)
            .is_some_and(|r| r.status != CheckStatus::Queued)
    });
    assert!(!ran_next);
}

#[test]
fn a_new_run_for_the_same_session_replaces_the_old_one() {
    let (publish, updates) = collector();
    let runner = TurnChecksRunner::new(publish);
    let first = runner
        .start("s1", vec![planned("slow", shell(slow_line()))])
        .expect("first");
    let second = runner
        .start("s1", vec![planned("quick", shell(PASS_LINE))])
        .expect("second");
    assert_ne!(first, second);
    let last = wait_done(&updates);
    assert_eq!(last.run_id, second);
    assert_eq!(last.results[0].status, CheckStatus::Passed);
}

#[test]
fn dispose_stops_every_run() {
    let (publish, updates) = collector();
    let runner = TurnChecksRunner::new(publish);
    runner
        .start("s1", vec![planned("slow", shell(slow_line()))])
        .expect("s1");
    runner
        .start("s2", vec![planned("slow", shell(slow_line()))])
        .expect("s2");
    sleep(Duration::from_millis(300));
    runner.dispose();
    let count = updates.lock().expect("lock").len();
    sleep(Duration::from_millis(300));
    assert_eq!(updates.lock().expect("lock").len(), count);
}
