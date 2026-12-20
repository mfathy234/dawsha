//! Service log lines: filtering run output by name, text and severity, and planning how the pane updates its rows (shared/serviceLogs.ts).

use std::sync::OnceLock;

use regex::Regex;

/// The output of one run, identified by the name shown in the logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceOutput {
    pub name: String,
    pub output: String,
}

/// One line on screen: which service wrote it, its text and its severity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRow {
    pub name: String,
    pub message: String,
    pub level: String,
}

/// How the pane brings its rows up to date with the newest ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowUpdate {
    Same,
    Append { from: usize, drop: usize },
    Rebuild,
}

fn ansi() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"\x1b\[[0-9;]*m").expect("ansi pattern"))
}

fn error_word() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?i)\b(?:error|failed|fatal|exception|fail)\b").expect("error pattern")
    })
}

fn warn_word() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"(?i)\bwarn(?:ing)?\b").expect("warn pattern"))
}

fn level_of(message: &str) -> &'static str {
    if error_word().is_match(message) {
        "error"
    } else if warn_word().is_match(message) {
        "warn"
    } else {
        "info"
    }
}

/// Matching lines across runs, newest first then reversed to read in order. Stops at `limit` rows.
pub fn service_lines(
    runs: &[ServiceOutput],
    query: &str,
    severity: &str,
    limit: usize,
) -> Vec<LogRow> {
    let needle = query.trim().to_lowercase();
    let mut rows: Vec<LogRow> = Vec::new();
    for run in runs.iter().rev() {
        for raw in run.output.split(['\r', '\n']).rev() {
            if rows.len() >= limit {
                break;
            }
            let plain = ansi().replace_all(raw, "");
            let message = plain.trim_end();
            if message.is_empty()
                || !format!("{} {}", run.name, message)
                    .to_lowercase()
                    .contains(&needle)
            {
                continue;
            }
            let level = level_of(message);
            if severity.is_empty() || level == severity {
                rows.push(LogRow {
                    name: run.name.clone(),
                    message: message.to_string(),
                    level: level.to_string(),
                });
            }
        }
    }
    rows.reverse();
    rows
}

fn same(a: &LogRow, b: &LogRow) -> bool {
    a.message == b.message && a.name == b.name && a.level == b.level
}

/// Works out how to move the shown rows to the next rows: nothing, append the tail, or rebuild from scratch.
pub fn plan_row_update(shown: &[LogRow], next: &[LogRow]) -> RowUpdate {
    let Some(last) = shown.last() else {
        return if next.is_empty() {
            RowUpdate::Same
        } else {
            RowUpdate::Append { from: 0, drop: 0 }
        };
    };
    for k in (0..next.len()).rev() {
        if !same(&next[k], last) {
            continue;
        }
        let back_limit = 3.min(shown.len() - 1).min(k);
        let aligned =
            (1..=back_limit).all(|back| same(&next[k - back], &shown[shown.len() - 1 - back]));
        if !aligned {
            continue;
        }
        let from = k + 1;
        if from > shown.len() {
            return RowUpdate::Rebuild;
        }
        let drop = shown.len() - from;
        return if from == next.len() && drop == 0 {
            RowUpdate::Same
        } else {
            RowUpdate::Append { from, drop }
        };
    }
    RowUpdate::Rebuild
}
