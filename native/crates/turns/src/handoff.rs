//! Handoff notes: the short brief a new agent gets when a session moves on, plus the saved-transcript names and request checks.

pub use crate::handoff_files::{
    handoff_file_name, parse_handoff_request, prune_handoffs, stale_handoffs, HandoffCut,
    HandoffRequest, StampParts,
};
use dawsha_agents::scan::Agent;
use regex::Regex;
use std::sync::LazyLock;

/// Files named in a handoff before the rest are counted.
pub const HANDOFF_MAX_FILES: usize = 30;
/// Output lines a handoff quotes at most.
pub const HANDOFF_OUTPUT_LINES: usize = 40;
/// Characters a single quoted or summarised line may hold.
pub const HANDOFF_LINE_MAX: usize = 200;
/// Characters a whole handoff may hold.
pub const HANDOFF_TOTAL_MAX: usize = 6000;
/// Saved handoff transcripts kept in the folder before the oldest are deleted.
pub const HANDOFF_KEEP_FILES: usize = 50;

static OSC: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").ok());
static CSI: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\x1b\[[0-9;?<=>]*[ -/]*[@-~]").ok());
static CHARSET: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\x1b[()][A-Za-z0-9]").ok());
static ESCAPE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\x1b[@-Z\\-_]").ok());
static CONTROL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[\x00-\x08\x0b-\x1f\x7f]").ok());
static ERROR_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)error|failed|failure|exception|traceback|timeout|timed out|fatal").ok()
});
static NO_ERROR: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(no|0|zero|without)\s+(errors?|failures?)\b|\b0 failed\b").ok()
});

/// Whether a check was a build or a test run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckKind {
    Build,
    Test,
}

/// The last build or test run in the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffCheck {
    pub kind: CheckKind,
    pub ok: bool,
    pub summary: Option<String>,
}

/// The plan the session was following, with how many steps are done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffPlan {
    pub title: Option<String>,
    pub done: usize,
    pub total: usize,
}

/// Everything a handoff note is built from.
#[derive(Debug, Clone, PartialEq)]
pub struct HandoffInput {
    pub from: Agent,
    pub project_name: String,
    pub title: Option<String>,
    pub files: Vec<String>,
    pub plan: Option<HandoffPlan>,
    pub check: Option<HandoffCheck>,
    pub output: String,
}

/// What a transcript handoff points the next agent at.
#[derive(Debug, Clone, PartialEq)]
pub struct TranscriptHandoffInput {
    pub from: Agent,
    pub project_name: String,
    pub title: Option<String>,
    pub files: Vec<String>,
    pub plan: Option<HandoffPlan>,
    pub check: Option<HandoffCheck>,
    pub output: String,
    pub transcript_path: String,
}

/// The name a handoff's agent has in the UI.
pub fn agent_label(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "Claude Code",
        Agent::Codex => "Codex",
        Agent::Agy => "Antigravity",
    }
}

/// The agent's key in file names and requests.
pub fn agent_key(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Agy => "agy",
    }
}

/// Removes escape sequences and stray control characters; tabs and newlines stay.
pub fn strip_ansi(text: &str) -> String {
    let mut out = text.to_string();
    for pattern in [&*OSC, &*CSI, &*CHARSET, &*ESCAPE] {
        if let Some(re) = pattern.as_ref() {
            out = re.replace_all(&out, "").into_owned();
        }
    }
    let joined = out.replace("\r\n", "\n");
    match CONTROL.as_ref() {
        Some(re) => re.replace_all(&joined, "").into_owned(),
        None => joined,
    }
}

/// Shortens a line to `limit` characters, ending with "..." when it was cut.
fn clip(line: &str, limit: usize) -> String {
    if line.chars().count() <= limit {
        return line.to_string();
    }
    let head: String = line.chars().take(limit.saturating_sub(3)).collect();
    format!("{head}...")
}

/// The last `count` lines of the output, cleaned, with blank lines at either end dropped.
pub fn tail_lines(output: &str, count: usize) -> Vec<String> {
    let mut lines: Vec<String> = strip_ansi(output)
        .split('\n')
        .map(|line| clip(line.trim_end(), HANDOFF_LINE_MAX))
        .collect();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    let first_filled = lines
        .iter()
        .position(|line| !line.trim().is_empty())
        .unwrap_or(lines.len());
    let kept = &lines[first_filled..];
    kept[kept.len().saturating_sub(count)..].to_vec()
}

/// The last line that reports a failure, ignoring lines that say nothing failed.
pub fn last_error_line(lines: &[String]) -> Option<String> {
    let error = ERROR_LINE.as_ref()?;
    let clean = NO_ERROR.as_ref()?;
    lines
        .iter()
        .rev()
        .map(|line| line.trim())
        .find(|line| !line.is_empty() && error.is_match(line) && !clean.is_match(line))
        .map(|line| clip(line, HANDOFF_LINE_MAX))
}

/// Changed paths from `git diff --numstat` lines, each path once, in first-seen order.
pub fn parse_numstat(text: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let parts: Vec<&str> = raw.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let path = parts[2..].join("\t").trim().to_string();
        if !path.is_empty() && !seen.contains(&path) {
            seen.push(path);
        }
    }
    seen
}

fn plan_text(plan: Option<&HandoffPlan>) -> (String, String) {
    let Some(plan) = plan.filter(|value| value.total > 0) else {
        return (String::new(), String::new());
    };
    let name = plan
        .title
        .as_ref()
        .map(|title| format!(" ({title})"))
        .unwrap_or_default();
    let left = plan.total.saturating_sub(plan.done);
    let done = format!("{} of {} plan steps done{name}.", plan.done, plan.total);
    let remaining = match left {
        0 => "All plan steps are done.".to_string(),
        1 => "1 plan step.".to_string(),
        n => format!("{n} plan steps."),
    };
    (done, remaining)
}

fn check_text(check: Option<&HandoffCheck>) -> String {
    let Some(check) = check else {
        return String::new();
    };
    let kind = match check.kind {
        CheckKind::Build => "build",
        CheckKind::Test => "test",
    };
    let state = if check.ok { "passed" } else { "failed" };
    let summary = check
        .summary
        .as_ref()
        .map(|text| format!(", {text}"))
        .unwrap_or_default();
    format!("Last {kind}: {state}{summary}.")
}

fn files_block(files: &[String]) -> Vec<String> {
    if files.is_empty() {
        return vec!["Files touched: none found".to_string()];
    }
    let shown = files.len().min(HANDOFF_MAX_FILES);
    let mut out = vec![format!("Files touched ({}):", files.len())];
    out.extend(files[..shown].iter().map(|file| format!("- {file}")));
    if files.len() > shown {
        out.push(format!("- and {} more", files.len() - shown));
    }
    out
}

fn last_error(check: Option<&HandoffCheck>, lines: &[String]) -> String {
    if let Some(check) = check.filter(|value| !value.ok) {
        let kind = match check.kind {
            CheckKind::Build => "build",
            CheckKind::Test => "test",
        };
        let summary = check
            .summary
            .as_ref()
            .map(|text| format!(": {text}"))
            .unwrap_or_default();
        return format!("{kind} failed{summary}");
    }
    last_error_line(lines).unwrap_or_else(|| "none seen".to_string())
}

/// The handoff note: goal, files, progress, last error, and as much recent output as fits.
pub fn build_handoff(input: &HandoffInput) -> String {
    let lines = tail_lines(&input.output, HANDOFF_OUTPUT_LINES);
    let (plan_done, plan_left) = plan_text(input.plan.as_ref());
    let done = [plan_done, check_text(input.check.as_ref())]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let goal = input
        .title
        .as_ref()
        .map(|title| clip(title, HANDOFF_LINE_MAX))
        .unwrap_or_else(|| "(not captured, describe it here)".to_string());
    let mut head = vec![
        format!(
            "Continue this task. Handoff from {} in {}.",
            agent_label(input.from),
            input.project_name
        ),
        String::new(),
        format!("Goal: {goal}"),
    ];
    head.extend(files_block(&input.files));
    head.push(format!(
        "What's done: {}",
        if done.is_empty() {
            "(not captured, describe it here)"
        } else {
            &done
        }
    ));
    head.push(format!(
        "What's left: {}",
        if plan_left.is_empty() {
            "(not captured, describe it here)"
        } else {
            &plan_left
        }
    ));
    head.push(format!(
        "Last error: {}",
        last_error(input.check.as_ref(), &lines)
    ));
    let head = head.join("\n");
    if lines.is_empty() {
        return head;
    }
    let heading =
        format!("\n\nRecent terminal output (last {HANDOFF_OUTPUT_LINES} lines at most):\n");
    let room = HANDOFF_TOTAL_MAX.saturating_sub(head.chars().count() + heading.chars().count());
    let mut kept: Vec<&str> = Vec::new();
    let mut used = 0;
    for line in lines.iter().rev() {
        used += line.chars().count() + 1;
        if used > room {
            break;
        }
        kept.insert(0, line);
    }
    if kept.is_empty() {
        head
    } else {
        format!("{head}{heading}{}", kept.join("\n"))
    }
}

/// The short prompt that points the next agent at the saved transcript instead of pasting a summary.
pub fn build_transcript_handoff(input: &TranscriptHandoffInput) -> String {
    let lines = tail_lines(&input.output, HANDOFF_OUTPUT_LINES);
    let goal = input
        .title
        .as_ref()
        .map(|title| clip(title, HANDOFF_LINE_MAX))
        .unwrap_or_else(|| "(not captured, see the transcript)".to_string());
    let (_, plan_left) = plan_text(input.plan.as_ref());
    let left = if plan_left.is_empty() {
        "(not captured, see the transcript)".to_string()
    } else {
        plan_left
    };
    let mut out = vec![
        format!(
            "Continue this task. First read the transcript file at \"{}\". It is the full conversation of the previous {} session in {}.",
            input.transcript_path,
            agent_label(input.from),
            input.project_name
        ),
        String::new(),
        format!("Goal: {goal}"),
    ];
    out.extend(files_block(&input.files));
    out.push(format!("What's left: {left}"));
    out.push(format!(
        "Last error: {}",
        last_error(input.check.as_ref(), &lines)
    ));
    out.push(String::new());
    out.push("Once you have read it, summarise in a few lines where things stand, then continue from there.".to_string());
    out.join("\n")
}
