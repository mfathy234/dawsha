//! What a session's timeline adds up to: the time in each state, the waits, the busiest files, the test
//! runs and the permissions, and which recording is certainly this session's.

use crate::frame::model::State;
use dawsha_core::recording::RecordingEntry;
use dawsha_timeline::timeline::{relative_path, TimelineEvent, TimelineKind};

const TOP_FILES: usize = 5;
/// The recorder starts a moment before the session's own start is stamped.
const SAME_START_MS: i64 = 5_000;

/// A stretch of time in one state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub state: State,
    pub start: i64,
    pub end: i64,
}

impl Segment {
    pub fn length(self) -> i64 {
        self.end - self.start
    }
}

/// The stretches between the state changes, the last one running to `end`.
pub fn segments(changes: &[(i64, State)], end: i64) -> Vec<Segment> {
    changes
        .iter()
        .enumerate()
        .filter_map(|(index, &(start, state))| {
            let stop = changes.get(index + 1).map_or(end.max(start), |next| next.0);
            (stop > start).then_some(Segment {
                state,
                start,
                end: stop,
            })
        })
        .collect()
}

/// The whole time spent in a state.
pub fn spent(segments: &[Segment], state: State) -> i64 {
    segments
        .iter()
        .filter(|segment| segment.state == state)
        .map(|segment| segment.length())
        .sum()
}

/// One file and how often it was edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Touched {
    pub path: String,
    pub edits: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Insights {
    /// Working, waiting on the person and done.
    pub time: Option<(i64, i64, i64)>,
    /// All the waiting and the longest wait.
    pub waits: Option<(i64, i64)>,
    pub files: Vec<Touched>,
    pub commands: usize,
    /// Each test run, passed or not.
    pub tests: Vec<bool>,
    /// Permission prompts, and how many of them were allowed and denied in Dawsha.
    pub permissions: Option<(usize, usize, usize)>,
}

pub fn insights(
    events: &[TimelineEvent],
    changes: &[(i64, State)],
    now: i64,
    folder: &str,
) -> Insights {
    let stretches = segments(changes, now);
    let needs: Vec<i64> = stretches
        .iter()
        .filter(|segment| segment.state == State::Needs)
        .map(|segment| segment.length())
        .collect();
    let mut files: Vec<Touched> = Vec::new();
    for event in events.iter().filter(|e| e.is_kind(TimelineKind::Edit)) {
        let Some(path) = event.path.as_deref() else {
            continue;
        };
        let path = relative_path(path, folder);
        match files.iter_mut().find(|file| file.path == path) {
            Some(file) => file.edits += 1,
            None => files.push(Touched { path, edits: 1 }),
        }
    }
    files.sort_by(|a, b| b.edits.cmp(&a.edits).then_with(|| a.path.cmp(&b.path)));
    files.truncate(TOP_FILES);
    let approvals: Vec<bool> = events
        .iter()
        .filter(|e| e.is_kind(TimelineKind::Approval))
        .map(|e| e.allowed == Some(true))
        .collect();
    let prompts = changes
        .iter()
        .filter(|(_, state)| *state == State::Needs)
        .count()
        .max(approvals.len());
    let allowed = approvals.iter().filter(|allowed| **allowed).count();
    Insights {
        time: (!stretches.is_empty()).then(|| {
            (
                spent(&stretches, State::Working),
                spent(&stretches, State::Needs),
                spent(&stretches, State::Done),
            )
        }),
        waits: needs
            .iter()
            .max()
            .map(|longest| (needs.iter().sum(), *longest)),
        files,
        commands: events
            .iter()
            .filter(|e| matches!(e.kind, TimelineKind::Command | TimelineKind::Test))
            .count(),
        tests: events
            .iter()
            .filter(|e| e.is_kind(TimelineKind::Test))
            .map(|e| e.ok.unwrap_or(e.failed.unwrap_or(0) == 0))
            .collect(),
        permissions: (prompts > 0).then_some((prompts, allowed, approvals.len() - allowed)),
    }
}

fn folder_key(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// The recording of the session started at `started_at` in `cwd`, only when exactly one fits: it carries
/// the session's number, the same folder and the same start.
pub fn matching_recording<'a>(
    entries: &'a [RecordingEntry],
    session: u64,
    started_at: i64,
    cwd: &str,
) -> Option<&'a RecordingEntry> {
    let number = session.to_string();
    let mut found = entries.iter().filter(|entry| {
        entry
            .id
            .rsplit('/')
            .next()
            .and_then(|name| name.rsplit_once('-'))
            .is_some_and(|(terminal, _)| terminal == number)
            && folder_key(&entry.cwd) == folder_key(cwd)
            && entry.started_at.abs_diff(started_at) <= SAME_START_MS.unsigned_abs()
    });
    found.next().filter(|_| found.next().is_none())
}
