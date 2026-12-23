use dawsha_agents::other_limits::{KnownLimits, OtherLimits};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const ID: &str = "019b2c4e-7f1a-7c33-9a1e-0123456789ab";

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dawsha-other-limits-{name}-{}",
        crate::support::unique()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn write_codex_home(name: &str) -> PathBuf {
    let home = temp(name);
    let text = serde_json::json!({
        "timestamp": "2026-10-29T10:00:00.000Z",
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "rate_limits": {"primary": {"used_percent": 30, "window_minutes": 300}}
        }
    })
    .to_string();
    let path = home
        .join("sessions")
        .join(format!("rollout-2026-10-29T10-00-00-{ID}.jsonl"));
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    std::fs::write(&path, text).expect("write");
    let file = std::fs::File::options()
        .write(true)
        .open(&path)
        .expect("open");
    file.set_modified(SystemTime::now()).expect("set time");
    home
}

#[test]
fn reads_codex_from_its_home_and_antigravity_from_its_program() {
    let home = write_codex_home("both");
    let program = Path::new("C:/agy/bin/agy.exe");
    let mut readers = OtherLimits::new();
    let known = readers.read(Some(home.as_path()), Some(program), 5_000, |_| {
        Some("Gemini Models\tWeekly Limit Remaining\t50%\n".to_string())
    });
    assert_eq!(known.codex.as_ref().map(|e| e.windows.len()), Some(1));
    assert_eq!(
        known.codex.as_ref().map(|e| e.windows[0].percent),
        Some(30.0)
    );
    let agy = known.agy.expect("agy reading");
    assert_eq!(agy.at, 5_000);
    assert_eq!(agy.windows[0].percent, 50.0);
}

#[test]
fn a_missing_home_or_program_gives_no_reading_and_runs_nothing() {
    let runs = Cell::new(0);
    let mut readers = OtherLimits::default();
    let known = readers.read(None, None, 1, |_| {
        runs.set(runs.get() + 1);
        Some(String::new())
    });
    assert_eq!(known, KnownLimits::default());
    assert_eq!(runs.get(), 0);
}

#[test]
fn repeated_polls_within_the_hold_do_not_run_agy_again() {
    let runs = Cell::new(0);
    let program = Path::new("agy.exe");
    let mut readers = OtherLimits::new();
    let run = |_: &Path| {
        runs.set(runs.get() + 1);
        Some("Gemini Models\tWeekly Limit Remaining\t90%\n".to_string())
    };
    let first = readers.read(None, Some(program), 1, run);
    let second = readers.read(None, Some(program), 2, run);
    assert_eq!(runs.get(), 1);
    assert_eq!(first.agy, second.agy);
}
