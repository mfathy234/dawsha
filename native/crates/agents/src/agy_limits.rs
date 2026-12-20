//! Antigravity's account limits: the quota rows `agy usage` prints, read the way the Electron app reads them. The program runs
//! with fixed arguments, without a shell, and never as a script shim.

use dawsha_accounts::{LimitEntry, LimitWindow};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// How long `agy usage` may run before it is stopped.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(10);
/// How much output is accepted; more than this counts as a failed run.
const MAX_OUTPUT: u64 = 256 * 1024;
/// How often a running `agy usage` is checked for an exit.
const POLL_EVERY: Duration = Duration::from_millis(20);

/// One quota row of `agy usage`: a model family, its window, the share left and when it resets.
#[derive(Clone, Debug, PartialEq)]
pub struct AgyUsageRow {
    pub name: String,
    /// Percent of the quota left, 0 to 100.
    pub remaining_pct: f64,
    pub window: String,
    /// Reset time in Unix milliseconds, when the row names one.
    pub resets_at: Option<i64>,
}

/// Rows of `agy usage`: "Gemini Models<TAB>Weekly Limit Remaining<TAB>0%<TAB>2026-12-24T16:00:01Z". Other lines are skipped.
pub fn parse_agy_usage(output: &str) -> Vec<AgyUsageRow> {
    output.lines().filter_map(parse_row).collect()
}

fn parse_row(line: &str) -> Option<AgyUsageRow> {
    let cells: Vec<&str> = line.split('\t').map(str::trim).collect();
    if cells.len() < 3 {
        return None;
    }
    let remaining = parse_percent(cells[2])?;
    let resets_at = cells
        .get(3)
        .filter(|cell| !cell.is_empty())
        .and_then(|cell| chrono::DateTime::parse_from_rfc3339(cell).ok())
        .map(|stamp| stamp.timestamp_millis());
    Some(AgyUsageRow {
        name: cells[0].to_string(),
        remaining_pct: remaining.clamp(0.0, 100.0),
        window: strip_suffix_ci(cells[1], "Remaining")
            .map_or(cells[1], str::trim_end)
            .to_string(),
        resets_at,
    })
}

/// A whole or decimal percentage such as "0%" or "12.5 %"; anything else is None.
fn parse_percent(cell: &str) -> Option<f64> {
    let number = cell.strip_suffix('%')?.trim_end();
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let valid = match number.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(number),
    };
    if valid {
        number.parse::<f64>().ok()
    } else {
        None
    }
}

/// The windows the rows describe, labelled by window length. The label carries the family name only when there is more than one row.
pub fn agy_limit_windows(rows: &[AgyUsageRow]) -> Vec<LimitWindow> {
    rows.iter()
        .map(|row| {
            let span = window_span(&row.window);
            let short = short_name(&row.name);
            LimitWindow {
                key: format!("{}_{span}", slug(short)),
                label: if rows.len() > 1 {
                    format!("{short} {span}")
                } else {
                    span.clone()
                },
                percent: (100.0 - row.remaining_pct).round(),
                resets_at: row.resets_at,
            }
        })
        .collect()
}

/// "week", "day", or the hours of a window such as "5-hour"; "limit" when none of these is named.
fn window_span(window: &str) -> String {
    let lower = window.to_lowercase();
    if lower.contains("week") {
        "week".to_string()
    } else if lower.contains("day") || lower.contains("daily") {
        "day".to_string()
    } else {
        hours_of(window)
            .map(|hours| format!("{hours}h"))
            .unwrap_or_else(|| "limit".to_string())
    }
}

/// The digits of the first "12h", "12-h" or "12 - h" in the text.
fn hours_of(window: &str) -> Option<&str> {
    let bytes = window.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        let digits = window.get(start..index)?;
        let rest = window.get(index..)?.trim_start();
        let rest = rest.strip_prefix('-').unwrap_or(rest).trim_start();
        if rest.starts_with(['h', 'H']) {
            return Some(digits);
        }
    }
    None
}

/// The family name without a trailing "Models" or "Model".
fn short_name(name: &str) -> &str {
    for suffix in ["Models", "Model"] {
        if let Some(head) = strip_suffix_ci(name, suffix) {
            if head.ends_with(char::is_whitespace) {
                return head.trim();
            }
        }
    }
    name.trim()
}

/// Lowercase, with every run of characters other than a-z or 0-9 replaced by one underscore.
fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut in_run = false;
    for c in text.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('_');
            in_run = true;
        }
    }
    out
}

fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = text.len().checked_sub(suffix.len())?;
    let head = text.get(..cut)?;
    let tail = text.get(cut..)?;
    tail.eq_ignore_ascii_case(suffix).then_some(head)
}

/// The Antigravity limit entry from `program usage`'s output, read at `now` (Unix milliseconds); None when there is no program, no output, or no readable row.
pub fn read_agy_limits(
    program: Option<&Path>,
    run: impl Fn(&Path) -> Option<String>,
    now: i64,
) -> Option<LimitEntry> {
    let output = run(program?)?;
    let windows = agy_limit_windows(&parse_agy_usage(&output));
    (!windows.is_empty()).then_some(LimitEntry { at: now, windows })
}

/// Runs `program usage` with no shell and returns its output when it exits cleanly within `RUN_TIMEOUT`; None for a script shim
/// (`.cmd`, `.bat`, `.ps1`), a program that will not start, a failed or timed-out run, or output over the size limit.
pub fn run_agy_usage(program: &Path) -> Option<String> {
    if is_script_shim(program) {
        return None;
    }
    let mut command = Command::new(program);
    command
        .arg("usage")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout
            .by_ref()
            .take(MAX_OUTPUT + 1)
            .read_to_end(&mut bytes)
            .ok()
            .map(|_| bytes)
    });
    let status = wait_within(&mut child, RUN_TIMEOUT)?;
    let bytes = reader.join().ok()??;
    if !status.success() || u64::try_from(bytes.len()).map_or(true, |len| len > MAX_OUTPUT) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn wait_within(
    child: &mut std::process::Child,
    limit: Duration,
) -> Option<std::process::ExitStatus> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if started.elapsed() < limit => thread::sleep(POLL_EVERY),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn is_script_shim(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("cmd")
                || ext.eq_ignore_ascii_case("bat")
                || ext.eq_ignore_ascii_case("ps1")
        })
}
