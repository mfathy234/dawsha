use dawsha_agents::agy_limits::{agy_limit_windows, read_agy_limits, run_agy_usage, AgyUsageRow};
use std::cell::Cell;
use std::path::{Path, PathBuf};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dawsha-agy-limits-{name}-{}",
        crate::support::unique()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn row(name: &str, remaining: f64, window: &str, resets_at: Option<i64>) -> AgyUsageRow {
    AgyUsageRow {
        name: name.into(),
        remaining_pct: remaining,
        window: window.into(),
        resets_at,
    }
}

#[test]
fn a_non_latin_family_name_keeps_the_key_ascii_and_does_not_panic() {
    let windows = agy_limit_windows(&[row("جيميني Models", 90.0, "Daily", None)]);
    assert_eq!(windows[0].key, "__day");
    assert_eq!(windows[0].label, "day");
    assert_eq!(windows[0].percent, 10.0);
}

#[test]
fn reads_the_entry_when_the_program_prints_rows() {
    let calls = Cell::new(0);
    let program = Path::new("C:/Program Files/agy/agy.exe");
    let entry = read_agy_limits(
        Some(program),
        |path| {
            calls.set(calls.get() + 1);
            assert_eq!(path, program);
            Some("Gemini Models\tWeekly Limit Remaining\t75%\n".to_string())
        },
        1_000,
    )
    .expect("entry");
    assert_eq!(calls.get(), 1);
    assert_eq!(entry.at, 1_000);
    assert_eq!(entry.windows[0].percent, 25.0);
}

#[test]
fn a_script_shim_is_never_run() {
    let dir = temp("shim");
    let shim = dir.join("agy.cmd");
    std::fs::write(
        &shim,
        "@echo off\r\necho Gemini\tWeekly Limit Remaining\t1%\r\n",
    )
    .expect("write");
    assert_eq!(run_agy_usage(&shim), None);
    let ps1 = dir.join("agy.PS1");
    std::fs::write(&ps1, "Write-Output 'x'").expect("write");
    assert_eq!(run_agy_usage(&ps1), None);
}
