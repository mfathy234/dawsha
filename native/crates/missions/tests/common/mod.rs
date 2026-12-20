#![allow(dead_code)]

use dawsha_missions::model::{Autonomy, MissionTask, Plan, Worker};
use dawsha_missions::quota::{LimitEntry, LimitStore, LimitWindow};
use std::path::PathBuf;
use std::time::{Duration, Instant};

static NEXT_FOLDER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A fresh folder under the system temp folder, named with the process id and a counter so parallel
/// runs and parallel tests asking for the same name do not collide. Returned as its real long path
/// (CI temp folders can be 8.3 short names).
pub fn temp_folder(name: &str) -> PathBuf {
    let index = NEXT_FOLDER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let folder = std::env::temp_dir().join(format!(
        "dawsha-missions-{name}-{}-{index}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("temp folder should be created");
    let real = std::fs::canonicalize(&folder).expect("the temp folder's real path");
    let text = real.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(plain) => PathBuf::from(plain),
        None => real.clone(),
    }
}

pub fn task(id: &str, path: &str, needs: &[&str]) -> MissionTask {
    MissionTask {
        id: id.into(),
        title: id.into(),
        milestone: "Core".into(),
        repo: "/repo".into(),
        paths: vec![path.into()],
        needs: needs.iter().map(|s| s.to_string()).collect(),
        tests: vec!["unit".into()],
        minutes: 30,
        quota: 10,
        verify_command: None,
    }
}

pub fn worker(id: &str, provider: &str) -> Worker {
    Worker {
        id: id.into(),
        provider: provider.into(),
        model: None,
    }
}

/// The sample plan of the Electron suite: tasks a, b (in src/lib) and c (depends on a).
pub fn plan() -> Plan {
    Plan {
        bases: None,
        title: "Demo".into(),
        constraints: "Offline".into(),
        tasks: vec![
            task("a", "src", &[]),
            task("b", "SRC/lib", &[]),
            task("c", "tests", &["a"]),
        ],
        workers: vec![worker("one", "claude"), worker("two", "claude")],
        reserve: 20,
        retries: 1,
        parallel: 2,
        autonomy: Autonomy::Continuous,
        allow_switch: None,
    }
}

/// Claude's reading: a weekly and an hourly window at `percent`, reset at 5,000,000 ms, taken at `at`.
pub fn limits(percent: f64, at: i64) -> LimitStore {
    let windows = vec![
        LimitWindow {
            key: "week".into(),
            label: "Weekly".into(),
            percent,
            resets_at: Some(5_000_000),
        },
        LimitWindow {
            key: "hour".into(),
            label: "Hourly".into(),
            percent: 10.0,
            resets_at: Some(5_000_000),
        },
    ];
    [("claude".to_string(), LimitEntry { windows, at })].into()
}

pub fn wait_until(timeout: Duration, mut check: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    check()
}

/// Claude's reading with no reset time, so it stays fresh whatever the clock says.
pub fn live_limits(percent: f64, at: i64) -> LimitStore {
    let windows = vec![LimitWindow {
        key: "week".into(),
        label: "Weekly".into(),
        percent,
        resets_at: None,
    }];
    [("claude".to_string(), LimitEntry { windows, at })].into()
}
