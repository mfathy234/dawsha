//! Text for pull request watch states: status lines, notices, failed-log trimming and the CI fix prompt.

use crate::watch::WatchState;

const LOG_LINES: usize = 40;
const LOG_CHARS: usize = 2500;

/// One failed check and its trimmed log, for the CI fix prompt.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FixLog {
    pub check: String,
    pub log: String,
}

/// A notification title and body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrNotice {
    pub title: String,
    pub body: String,
}

const SIGNALS: [&str; 13] = [
    "error",
    "fail",
    "✗",
    "✖",
    "×",
    "exception",
    "assert",
    "panic",
    "cannot",
    "undefined",
    "not found",
    "expected",
    "##[error]",
];
const PR_MARKERS: [&str; 3] = ["/pullrequest/", "/pull-requests/", "/pull/"];

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            while matches!(chars.peek(), Some(d) if d.is_ascii_digit() || *d == ';') {
                chars.next();
            }
            if matches!(chars.peek(), Some(l) if l.is_ascii_alphabetic()) {
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out
}

fn stamp_len(s: &[char]) -> Option<usize> {
    const SHAPE: &str = "dddd-dd-ddTdd:dd:dd";
    if s.len() < SHAPE.len() {
        return None;
    }
    for (i, shape) in SHAPE.chars().enumerate() {
        let matches = if shape == 'd' {
            s[i].is_ascii_digit()
        } else {
            s[i] == shape
        };
        if !matches {
            return None;
        }
    }
    let mut i = SHAPE.len();
    if s.get(i) == Some(&'.') {
        let start = i + 1;
        let mut end = start;
        while s.get(end).is_some_and(char::is_ascii_digit) {
            end += 1;
        }
        if end == start {
            return None;
        }
        i = end;
    }
    if s.get(i) != Some(&'Z') {
        return None;
    }
    i += 1;
    if s.get(i).is_some_and(|c| c.is_whitespace()) {
        i += 1;
    }
    Some(i)
}

fn strip_stamps(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < chars.len() {
        match stamp_len(&chars[i..]) {
            Some(len) => i += len,
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

fn is_signal(line: &str) -> bool {
    let lower = line.to_lowercase();
    SIGNALS.iter().any(|signal| lower.contains(signal))
}

pub fn check_name(check: &crate::watch::WatchCheck) -> String {
    if check.workflow.is_empty() {
        check.name.clone()
    } else {
        format!("{} / {}", check.workflow, check.name)
    }
}

/// Keeps the failure lines of a failed run's log with two lines of context, without colours or timestamps, capped in size.
pub fn trim_failed_log(raw: &str, max_lines: usize, max_chars: usize) -> String {
    let cleaned = strip_ansi(raw).replace('\r', "");
    let lines: Vec<String> = cleaned
        .split('\n')
        .map(|line| {
            let parts: Vec<&str> = line.split('\t').collect();
            let body = if parts.len() >= 3 {
                parts[2..].join(" ")
            } else {
                line.to_owned()
            };
            strip_stamps(&body).trim_end().to_owned()
        })
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    let mut keep = std::collections::BTreeSet::new();
    for (index, line) in lines.iter().enumerate() {
        if is_signal(line) {
            let from = index.saturating_sub(2);
            let to = (index + 2).min(lines.len() - 1);
            keep.extend(from..=to);
        }
    }
    let picked: Vec<usize> = if keep.is_empty() {
        (0..lines.len()).collect()
    } else {
        keep.into_iter().collect()
    };
    let start = picked.len().saturating_sub(max_lines);
    let joined = picked[start..]
        .iter()
        .map(|index| lines[*index].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let count = joined.chars().count();
    if count > max_chars {
        let tail: String = joined.chars().skip(count - max_chars).collect();
        format!("...{tail}")
    } else {
        joined
    }
}

/// Trims with the default limits.
pub fn trim_failed_log_default(raw: &str) -> String {
    trim_failed_log(raw, LOG_LINES, LOG_CHARS)
}

/// The message sent to the agent when CI failed: the PR, each failed check and its trimmed log.
pub fn fix_ci_message(number: u64, logs: &[FixLog]) -> String {
    let body = logs
        .iter()
        .map(|entry| {
            if entry.log.is_empty() {
                format!("{}: no log was available.", entry.check)
            } else {
                format!("{}: {}", entry.check, entry.log)
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    format!("CI failed on PR #{number}: {body}\n\nFix it and push.")
}

/// "PR #34: checks running", as the session's status line shows it.
pub fn pr_line(state: &WatchState) -> String {
    let head = format!("PR #{}", state.number);
    if state.provider.as_deref() == Some("azure")
        && state.pipeline.as_deref() == Some("passed")
        && state.state == "OPEN"
    {
        return format!("{head}: checks passed");
    }
    match state.phase.as_str() {
        "running" => format!("{head}: checks running"),
        "failed" => format!("{head}: checks failed ({})", state.failed_count),
        "ready" => format!("{head}: ready to merge"),
        "merged" => format!("{head}: merged"),
        "closed" => format!("{head}: closed"),
        "draft" => format!("{head}: draft"),
        "conflicts" => format!("{head}: has conflicts"),
        "link" => head,
        _ if state.review_decision == "CHANGES_REQUESTED" => {
            format!("{head}: changes requested")
        }
        _ if state.merge_state == "BEHIND" => format!("{head}: behind the base branch"),
        _ => format!("{head}: waiting for review"),
    }
}

/// The newest pull request URL in some terminal text, with its number.
pub fn find_pr_url(output: &str) -> Option<(u64, String)> {
    let mut found = None;
    let mut rest = output;
    while let Some(start) = rest.find("https://") {
        let tail = &rest[start..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']'))
            .unwrap_or(tail.len());
        let token = &tail[..end];
        if let Some((number, stop)) = pull_number(token) {
            found = Some((number, token[..stop].to_owned()));
        }
        rest = &tail[end..];
    }
    found
}

/// The number after the first pull request marker in a URL, and where the match ends.
fn pull_number(token: &str) -> Option<(u64, usize)> {
    PR_MARKERS.iter().find_map(|marker| {
        token.match_indices(marker).find_map(|(at, _)| {
            let digits_start = at + marker.len();
            let digits: String = token[digits_start..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            let number: u64 = digits.parse().ok()?;
            (number > 0 && number < 1_000_000_000).then_some((number, digits_start + digits.len()))
        })
    })
}

/// Tells the user what a merge or close did, for the tidy-up note.
pub fn tidy_note(state: &WatchState) -> String {
    let verb = if state.phase == "merged" {
        "Merged as"
    } else {
        "Closed with"
    };
    format!("{verb} PR #{}", state.number)
}

/// A notification when the phase moves to one worth telling, else None.
pub fn pr_notice(before: Option<&str>, state: &WatchState) -> Option<PrNotice> {
    if before == Some(state.phase.as_str()) {
        return None;
    }
    let name = if state.title.is_empty() {
        format!("#{}", state.number)
    } else {
        format!("#{} {}", state.number, state.title)
    };
    match state.phase.as_str() {
        "failed" => Some(PrNotice {
            title: format!("Checks failed on PR #{}", state.number),
            body: format!(
                "{} failing: {}",
                state.failed_count,
                state
                    .failed
                    .iter()
                    .take(3)
                    .map(|check| check.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }),
        "ready" => Some(PrNotice {
            title: format!("PR #{} is ready to merge", state.number),
            body: name,
        }),
        "merged" => Some(PrNotice {
            title: format!("PR #{} was merged", state.number),
            body: name,
        }),
        _ => None,
    }
}
