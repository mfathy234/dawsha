use dawsha_accounts::LimitWindow;
use dawsha_agents::agy_limits::{
    agy_limit_windows, parse_agy_usage, read_agy_limits, run_agy_usage, AgyUsageRow,
};
use std::cell::Cell;
use std::path::{Path, PathBuf};

const RESET_MS: i64 = 1_798_128_001_000;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-agy-limits-{name}-{}", std::process::id()));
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
fn reads_the_usage_rows_and_their_reset_time() {
    let rows = parse_agy_usage("Gemini Models\tWeekly Limit Remaining\t0%\t2026-12-24T16:00:01Z\n");
    assert_eq!(
        rows,
        vec![row("Gemini Models", 0.0, "Weekly Limit", Some(RESET_MS))]
    );
    let windows = agy_limit_windows(&rows);
    assert_eq!(
        windows,
        vec![LimitWindow {
            key: "gemini_week".into(),
            label: "week".into(),
            percent: 100.0,
            resets_at: Some(RESET_MS),
        }]
    );
}

#[test]
fn skips_lines_that_are_not_rows() {
    assert!(parse_agy_usage("Sign in required").is_empty());
    assert!(parse_agy_usage("").is_empty());
    assert!(parse_agy_usage("Gemini\tWeekly\tninety%\n").is_empty());
    assert!(parse_agy_usage("Gemini\tWeekly\t50\n").is_empty());
    assert!(parse_agy_usage("a\tb\n").is_empty());
}

#[test]
fn accepts_decimal_and_windows_line_endings() {
    let rows = parse_agy_usage("Gemini Models\tDaily Limit Remaining\t12.5 %\r\nClaude Models\t5-hour Limit Remaining\t100%\r\n");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].remaining_pct, 12.5);
    assert_eq!(rows[0].resets_at, None);
    assert_eq!(rows[1].window, "5-hour Limit");
}

#[test]
fn labels_each_family_when_there_are_several_rows() {
    let rows = vec![
        row("Gemini Models", 80.0, "Weekly Limit", None),
        row("Claude Opus Models", 60.0, "5-hour Limit", None),
    ];
    let windows = agy_limit_windows(&rows);
    assert_eq!(windows[0].label, "Gemini week");
    assert_eq!(windows[0].key, "gemini_week");
    assert_eq!(windows[0].percent, 20.0);
    assert_eq!(windows[1].label, "Claude Opus 5h");
    assert_eq!(windows[1].key, "claude_opus_5h");
    assert_eq!(windows[1].percent, 40.0);
}

#[test]
fn names_a_window_without_a_known_span_as_a_limit() {
    let windows = agy_limit_windows(&[row("Gemini", 50.0, "Monthly", None)]);
    assert_eq!(windows[0].label, "limit");
    assert_eq!(windows[0].key, "gemini_limit");
    assert_eq!(windows[0].percent, 50.0);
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
fn gives_nothing_without_a_program_or_readable_output() {
    let calls = Cell::new(0);
    let counting = |_: &Path| {
        calls.set(calls.get() + 1);
        Some("Gemini\tWeekly Limit Remaining\t1%\n".to_string())
    };
    assert_eq!(read_agy_limits(None, counting, 1), None);
    assert_eq!(calls.get(), 0, "no program means nothing is run");
    assert_eq!(
        read_agy_limits(Some(Path::new("agy.exe")), |_| None, 1),
        None
    );
    assert_eq!(
        read_agy_limits(
            Some(Path::new("agy.exe")),
            |_| Some("Sign in required".into()),
            1
        ),
        None
    );
}

#[test]
fn a_missing_program_gives_no_output() {
    let missing = temp("missing").join("agy.exe");
    assert_eq!(run_agy_usage(&missing), None);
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
