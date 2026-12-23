//! Gathers what the app knows about a file's lines into the editor's marks.

use crate::app::files::editor::EditorDocument;
use crate::files_ui::{DiagnosticSeverity, FilesState};
use crate::ui::code_editor::{
    AgentSign, Breakpoint, Change, Coverage, Decoration, Marks, RangeMark, TestMark,
};
use dawsha_debug::model::SessionState;
use dawsha_testing::model::TestOutcome;
use std::sync::{Arc, Mutex, PoisonError};

/// Above this many lines the change bars follow the file on disk, not every keystroke.
const LIVE_DIFF_LINES: usize = 10_000;

type Bars = Vec<(usize, Change)>;

/// The committed text of an open file and Git's changes to it as saved.
#[derive(Debug, Clone, Default)]
pub struct GitMarks {
    pub base: String,
    pub hunks: Vec<crate::files_ui::ScmHunk>,
    live: Arc<Mutex<Option<((u64, u64), Bars)>>>,
}

impl GitMarks {
    pub fn new(base: String, hunks: Vec<crate::files_ui::ScmHunk>) -> Self {
        Self {
            base,
            hunks,
            live: Arc::default(),
        }
    }

    /// The change bar of each changed line, counted from zero.
    pub fn bars(&self, document: &EditorDocument) -> Bars {
        let buffer = document.editor.buffer();
        if buffer.line_count() > LIVE_DIFF_LINES {
            return saved_bars(&self.hunks);
        }
        let key = (buffer.id(), buffer.revision());
        let mut held = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((known, bars)) = held.as_ref() {
            if *known == key {
                return bars.clone();
            }
        }
        let bars = changed_lines(&self.base, &buffer.text());
        *held = Some((key, bars.clone()));
        bars
    }
}

fn changed_lines(base: &str, text: &str) -> Bars {
    let base = base.replace("\r\n", "\n");
    let mut bars = Bars::new();
    let (before, after) = (
        dawsha_files::split_lines(&base),
        dawsha_files::split_lines(text),
    );
    let mut shift: isize = 0;
    for hunk in dawsha_files::diff_hunks(&before, &after) {
        let at = hunk.start.saturating_add_signed(shift);
        let removed = hunk.end - hunk.start;
        if hunk.lines.is_empty() {
            bars.push((at, Change::Removed));
        }
        let kind = if removed == 0 {
            Change::Added
        } else {
            Change::Edited
        };
        bars.extend((at..at + hunk.lines.len()).map(|line| (line, kind)));
        shift += hunk.lines.len() as isize - removed as isize;
    }
    bars
}

fn saved_bars(hunks: &[crate::files_ui::ScmHunk]) -> Bars {
    let mut bars = Bars::new();
    for hunk in hunks {
        let mut line = hunk.coordinates[2].saturating_sub(1);
        let mut removed = false;
        for row in hunk.patch.lines().skip(1) {
            match row.chars().next() {
                Some('+') => {
                    let kind = if removed {
                        Change::Edited
                    } else {
                        Change::Added
                    };
                    bars.push((line, kind));
                    line += 1;
                }
                Some('-') => removed = true,
                Some(' ') => {
                    if removed && bars.last().is_none_or(|(at, _)| *at + 1 != line) {
                        bars.push((line, Change::Removed));
                    }
                    removed = false;
                    line += 1;
                }
                _ => {}
            }
        }
    }
    bars
}

/// The marks of the open document at `path`.
pub fn collect(state: &FilesState, path: &str, document: &EditorDocument) -> Marks {
    let mut marks = Marks::default();
    let buffer = document.editor.buffer();
    let same = |other: &str| other.replace('\\', "/") == path.replace('\\', "/");
    for diagnostic in state
        .diagnostics
        .iter()
        .chain(&state.build_diagnostics)
        .filter(|diagnostic| same(&diagnostic.path))
    {
        let line = diagnostic.line.saturating_sub(1);
        let (Some(start), Some(text)) = (buffer.line_start(line), buffer.line(line)) else {
            continue;
        };
        let indent = text.chars().take_while(|ch| ch.is_whitespace()).count();
        let end = start + text.chars().count();
        marks.ranges.push(RangeMark {
            range: (start + indent).min(end)..end,
            kind: match diagnostic.severity {
                DiagnosticSeverity::Error => Decoration::Error,
                DiagnosticSeverity::Warning => Decoration::Warning,
                DiagnosticSeverity::Information | DiagnosticSeverity::Hint => Decoration::Info,
            },
            hover: Some(diagnostic.message.lines().next().unwrap_or_default().into()),
        });
    }
    for (_, items) in state
        .debug
        .breakpoints
        .iter()
        .filter(|(file, _)| same(file))
    {
        for item in items {
            let conditional = item.condition.is_some()
                || item.hit_condition.is_some()
                || item.log_message.is_some();
            marks.line(item.line.saturating_sub(1)).breakpoint = Some(if !item.enabled {
                Breakpoint::Off
            } else if conditional {
                Breakpoint::Conditional
            } else {
                Breakpoint::On
            });
        }
    }
    let paused = state
        .debug
        .session
        .as_ref()
        .is_some_and(|session| session.state == SessionState::Paused);
    if let Some(frame) = state
        .debug
        .selected_frame
        .filter(|_| paused)
        .and_then(|at| state.debug.stack.get(at))
        .filter(|frame| frame.file.as_deref().is_some_and(same))
    {
        let line = usize::try_from(frame.line).unwrap_or(1);
        marks.line(line.saturating_sub(1)).current = true;
    }
    for test in &state.testing.tests {
        let (Some(file), Some(line)) = (&test.file, test.line) else {
            continue;
        };
        if !same(file) {
            continue;
        }
        let shown = match state.testing.results.get(&test.id).map(|r| r.outcome) {
            Some(TestOutcome::Pass) => TestMark::Passed,
            Some(TestOutcome::Fail) => TestMark::Failed,
            Some(TestOutcome::Skip) => TestMark::Skipped,
            None if state.testing.running => TestMark::Running,
            None => TestMark::NotRun,
        };
        marks.line((line as usize).saturating_sub(1)).test = Some(shown);
    }
    if let Some((_, lines)) = state.editor_ui.coverage.iter().find(|(file, _)| same(file)) {
        for line in lines {
            marks.line((line.line as usize).saturating_sub(1)).coverage = Some(if line.partial {
                Coverage::Partial
            } else if line.hits > 0 {
                Coverage::Hit
            } else {
                Coverage::Miss
            });
        }
    }
    let bars = state
        .editor_ui
        .git
        .get(path)
        .map(|git| git.bars(document))
        .unwrap_or_default();
    for &(line, change) in &bars {
        marks.line(line).change = Some(change);
    }
    if let Some((_, sources)) = state
        .scm
        .panel
        .blame
        .as_ref()
        .filter(|(file, _)| same(file))
    {
        let added: Vec<u32> = bars
            .iter()
            .filter(|(_, change)| *change != Change::Removed)
            .filter_map(|(line, _)| u32::try_from(line + 1).ok())
            .collect();
        for (line, blame) in dawsha_status::activity::blame_lines(&added, sources) {
            let letter = blame.agent.as_deref().map_or_else(
                || "\u{2022}".to_string(),
                |agent| agent.chars().take(1).flat_map(char::to_uppercase).collect(),
            );
            let who = if blame.task.is_empty() {
                blame.label.clone()
            } else {
                format!("{}: {}", blame.label, blame.task)
            };
            marks.line((line as usize).saturating_sub(1)).agent = Some(AgentSign { letter, who });
        }
    }
    marks
}
