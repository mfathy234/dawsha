//! Checks that run after an agent's reply: which commands a project picked, how a run reads, and what goes back to the agent.

use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Most checks a project can pick.
pub const MAX_CHECKS: usize = 8;
/// Failed runs sent to the agent by themselves in a row, at most.
pub const MAX_AUTO_SENDS: usize = 2;
/// Characters of output kept for Show full output.
pub const OUTPUT_KEEP: usize = 60_000;
/// Opening words of the message that sends failures back to the agent.
pub const CHECKS_MESSAGE_PREFIX: &str = "These checks failed after your last reply";

const ID_MAX_CHARS: usize = 512;
const EXCERPT_LINES: usize = 6;
const LINE_MAX_CHARS: usize = 160;

/// One project's picked commands and whether failures go back to the agent automatically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnChecksConfig {
    /// Ids of the project's run commands, in order.
    pub command_ids: Vec<String>,
    /// Send failures to the agent without asking.
    pub auto_send: bool,
}

/// Where a check run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Queued,
    Running,
    Passed,
    Failed,
}

/// What one check reported.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckResult {
    pub command_id: String,
    /// What to show for the command, e.g. `npm test`.
    pub display: String,
    pub status: CheckStatus,
    pub exit_code: Option<i32>,
    pub seconds: f64,
    /// "2 of 148 failed", or empty when the output gave no counts.
    pub counts: String,
    /// A few lines of the failing output.
    pub excerpt: String,
    /// The end of the output, for Show full output.
    pub output: String,
}

/// A snapshot of every check in one run, sent to the window.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckRunUpdate {
    pub run_id: String,
    pub session_id: String,
    pub results: Vec<CheckResult>,
    pub done: bool,
}

static ANSI: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").ok());
static MARKER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:✕|×|✗|FAIL\b|●|Failed\b|error\b|Error:|AssertionError|[0-9]+\)\s)").ok()
});
static VITEST: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"Tests\s+(?:([0-9]+) failed\s*\|\s*)?(?:([0-9]+) passed)?.*?\(([0-9]+)\)").ok()
});
static JEST: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"Tests:\s+(?:([0-9]+) failed,\s*)?(?:[^\n]*?)([0-9]+) total").ok()
});
static DOTNET: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"Failed:\s+([0-9]+),\s*Passed:\s+[0-9]+,\s*Skipped:\s+[0-9]+,\s*Total:\s+([0-9]+)")
        .ok()
});

/// Removes terminal colour and cursor codes.
pub fn strip_ansi(text: &str) -> String {
    match ANSI.as_ref() {
        Some(re) => re.replace_all(text, "").into_owned(),
        None => text.to_string(),
    }
}

/// Keeps well-formed entries for the projects that exist: no empty lists, no junk ids, at most eight commands.
pub fn sanitize_turn_checks(
    raw: &serde_json::Value,
    project_ids: &[&str],
) -> BTreeMap<String, TurnChecksConfig> {
    let mut out = BTreeMap::new();
    let Some(entries) = raw.as_object() else {
        return out;
    };
    for (id, entry) in entries {
        if !project_ids.contains(&id.as_str()) {
            continue;
        }
        let Some(value) = entry.as_object() else {
            continue;
        };
        let mut command_ids: Vec<String> = Vec::new();
        for item in value
            .get("commandIds")
            .and_then(|ids| ids.as_array())
            .into_iter()
            .flatten()
        {
            let Some(text) = item.as_str() else {
                continue;
            };
            let well_formed =
                !text.is_empty() && text.chars().count() <= ID_MAX_CHARS && !text.contains('\0');
            if well_formed && !command_ids.iter().any(|known| known == text) {
                command_ids.push(text.to_string());
            }
        }
        command_ids.truncate(MAX_CHECKS);
        if !command_ids.is_empty() {
            let auto_send = value.get("autoSend").and_then(|flag| flag.as_bool()) == Some(true);
            out.insert(
                id.clone(),
                TurnChecksConfig {
                    command_ids,
                    auto_send,
                },
            );
        }
    }
    out
}

/// Parses one of the known test summaries and returns (failed, total) when something failed.
fn count_from(
    re: &LazyLock<Option<Regex>>,
    text: &str,
    failed_group: usize,
    total_group: usize,
) -> Option<(u64, u64)> {
    let caps = re.as_ref()?.captures(text)?;
    let failed: u64 = caps.get(failed_group)?.as_str().parse().ok()?;
    let total: u64 = caps.get(total_group)?.as_str().parse().ok()?;
    (failed > 0).then_some((failed, total))
}

/// "2 of 148 failed" from vitest, jest or dotnet output; empty when the output has none of those summaries.
pub fn failure_counts(output: &str) -> String {
    let text = strip_ansi(output);
    let found = count_from(&VITEST, &text, 1, 3)
        .or_else(|| count_from(&JEST, &text, 1, 2))
        .or_else(|| count_from(&DOTNET, &text, 1, 2));
    match found {
        Some((failed, total)) => format!("{failed} of {total} failed"),
        None => String::new(),
    }
}

fn clip(line: &str) -> String {
    if line.chars().count() > LINE_MAX_CHARS {
        let head: String = line.chars().take(LINE_MAX_CHARS).collect();
        format!("{head}…")
    } else {
        line.to_string()
    }
}

/// A few lines worth reading: from the first failure marker, or else the last lines of the output.
pub fn failure_excerpt(output: &str) -> String {
    let stripped = strip_ansi(output).replace('\r', "");
    let lines: Vec<&str> = stripped.split('\n').map(str::trim_end).collect();
    let last = lines.len().saturating_sub(1);
    let kept: Vec<&str> = lines
        .iter()
        .enumerate()
        .filter(|(index, line)| !line.is_empty() || (*index > 0 && *index < last))
        .map(|(_, line)| *line)
        .collect();
    let is_marker = |line: &str| MARKER.as_ref().is_some_and(|re| re.is_match(line));
    let body: Vec<&str> = match kept.iter().position(|line| is_marker(line)) {
        Some(start) => kept
            .iter()
            .skip(start)
            .take(EXCERPT_LINES)
            .copied()
            .collect(),
        None => {
            let filled: Vec<&str> = kept
                .iter()
                .filter(|line| !line.trim().is_empty())
                .copied()
                .collect();
            filled
                .iter()
                .skip(filled.len().saturating_sub(EXCERPT_LINES))
                .copied()
                .collect()
        }
    };
    let joined = body
        .iter()
        .map(|line| clip(line))
        .collect::<Vec<_>>()
        .join("\n");
    joined.trim_end().to_string()
}

/// "6s", "1m 12s": whole seconds, minutes and zero-padded seconds past a minute.
pub fn format_seconds(seconds: f64) -> String {
    let whole = seconds.round().max(0.0) as u64;
    if whole < 60 {
        format!("{whole}s")
    } else {
        format!("{}m {:02}s", whole / 60, whole % 60)
    }
}

/// The right-hand text of a check row.
pub fn status_text(result: &CheckResult) -> String {
    let time = format_seconds(result.seconds);
    match result.status {
        CheckStatus::Queued => "waiting".to_string(),
        CheckStatus::Running => "running…".to_string(),
        CheckStatus::Passed => format!("passed · {time}"),
        CheckStatus::Failed => {
            let reason = match (result.counts.is_empty(), result.exit_code) {
                (false, _) => result.counts.clone(),
                (true, None) => "could not run".to_string(),
                (true, Some(code)) => format!("failed, exit {code}"),
            };
            format!("{reason} · {time}")
        }
    }
}

/// True when every check has finished, passed or failed, and there is at least one.
pub fn checks_finished(results: &[CheckResult]) -> bool {
    !results.is_empty()
        && results
            .iter()
            .all(|result| matches!(result.status, CheckStatus::Passed | CheckStatus::Failed))
}

/// The message that sends the failed checks back to the agent: their names, counts and lines.
pub fn failure_message(results: &[CheckResult]) -> String {
    let parts: Vec<String> = results
        .iter()
        .filter(|result| result.status == CheckStatus::Failed)
        .map(|result| {
            let counts = if result.counts.is_empty() {
                "failed"
            } else {
                result.counts.as_str()
            };
            let head = format!("{}: {counts}", result.display);
            if result.excerpt.is_empty() {
                head
            } else {
                format!("{head}\n{}", result.excerpt)
            }
        })
        .collect();
    format!(
        "{CHECKS_MESSAGE_PREFIX}.\n\n{}\n\nPlease fix them.",
        parts.join("\n\n")
    )
}

/// Whether a failed run goes to the agent by itself: the project allows it and fewer than two went out in a row.
pub fn should_auto_send(
    config: Option<&TurnChecksConfig>,
    failed_count: usize,
    streak: usize,
) -> bool {
    config.is_some_and(|value| value.auto_send) && failed_count > 0 && streak < MAX_AUTO_SENDS
}

/// True when a user message is one of ours, so a reply to it continues a run of automatic sends.
pub fn is_failure_message(text: &str) -> bool {
    text.trim_start().starts_with(CHECKS_MESSAGE_PREFIX)
}
