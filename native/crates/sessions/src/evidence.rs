//! The metadata a transcript carries about its own activity: the branch it ran on, when it started and ended, and when it was active.

use dawsha_agents::scan::Agent;
use dawsha_timeline::transcript::{parse_time, records};
use serde_json::Value;

/// Activity further apart than this is a break, not work.
pub const ACTIVE_GAP_MS: i64 = 5 * 60_000;
/// A lone message still counts as a minute of work.
const MIN_SPAN_MS: i64 = 60_000;

/// What a transcript's own timestamps and branch say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Evidence {
    pub branch: Option<String>,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    /// When the session was active; None when the transcript has no timestamps.
    pub spans: Option<Vec<(i64, i64)>>,
}

/// Merges activity times into the spans the session was active in. Times less than `gap` apart share a span,
/// and each span lasts at least a minute.
pub fn active_spans(times: &[i64], gap: i64) -> Vec<(i64, i64)> {
    let mut sorted = times.to_vec();
    sorted.sort_unstable();
    let mut spans: Vec<(i64, i64)> = Vec::new();
    for at in sorted {
        if let Some(last) = spans.last_mut() {
            if at - last.1 <= gap {
                last.1 = at;
                continue;
            }
        }
        spans.push((at, at));
    }
    spans
        .into_iter()
        .map(|(start, end)| (start, end.max(start + MIN_SPAN_MS)))
        .collect()
}

fn time_of(value: Option<&Value>) -> Option<i64> {
    value.and_then(Value::as_str).and_then(parse_time)
}

fn branch_of(text: Option<&str>) -> Option<String> {
    text.filter(|b| !b.is_empty()).map(str::to_string)
}

/// The branch, start, end and active spans of a session from the sample of its transcript.
pub fn session_evidence(agent: Agent, text: &str) -> Evidence {
    let mut times = Vec::new();
    let mut branch = None;
    for record in records(text) {
        times.extend(time_of(record.get("timestamp")));
        if agent == Agent::Agy {
            times.extend(time_of(record.get("created_at")));
        }
        let payload = record.get("payload");
        if agent == Agent::Claude {
            if let Some(name) = record.get("gitBranch").and_then(Value::as_str) {
                branch = branch_of(Some(name));
            }
        }
        if agent == Agent::Codex
            && record.get("type").and_then(Value::as_str) == Some("session_meta")
        {
            times.extend(time_of(payload.and_then(|p| p.get("timestamp"))));
            let git = payload.and_then(|p| p.get("git"));
            if let Some(name) = git.and_then(|g| g.get("branch")).and_then(Value::as_str) {
                branch = branch_of(Some(name));
            }
        }
    }
    let spans = (!times.is_empty()).then(|| active_spans(&times, ACTIVE_GAP_MS));
    Evidence {
        branch,
        started_at: times.iter().copied().min(),
        ended_at: times.iter().copied().max(),
        spans,
    }
}
