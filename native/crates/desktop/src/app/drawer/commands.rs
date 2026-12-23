//! The drawer's "Commands" view: what ran in its shell, read from the shell's history, with the exit
//! codes and durations the shell reported.

use super::{blur, REQUESTS};
use crate::app::{App, Msg};
use crate::pane::Kind;
use crate::term_blocks::{self, BlockKind};
use dawsha_core::ids::SessionId;
use dawsha_core::message::{HistoryRow, Message};
use iced::keyboard::{self, key};
use iced::Task;
use std::collections::BTreeSet;

/// The most commands kept, as the released drawer keeps them.
const KEPT: usize = 200;

/// A command the shell reported as finished.
#[derive(Debug, Clone)]
pub struct Done {
    pub command: String,
    pub exit: Option<i64>,
    pub duration_ms: u64,
}

/// One command of the list.
#[derive(Debug, Clone)]
pub struct Run {
    pub command: String,
    pub output: String,
    pub exit: Option<i64>,
    pub duration_ms: Option<u64>,
}

impl Run {
    pub fn failed(&self) -> bool {
        self.exit.is_some_and(|code| code != 0)
    }
}

#[derive(Debug, Default)]
pub struct Commands {
    pub filter: String,
    pub runs: Vec<Run>,
    pub folded: BTreeSet<usize>,
    /// The history read still waited for.
    pub request: Option<u64>,
}

impl Commands {
    /// The runs the filter leaves, with only the matching lines of an output whose command does not match.
    pub fn shown(&self) -> Vec<(usize, &Run, String)> {
        let needle = self.filter.trim().to_lowercase();
        self.runs
            .iter()
            .enumerate()
            .filter_map(|(at, run)| {
                if needle.is_empty() || run.command.to_lowercase().contains(&needle) {
                    return Some((at, run, run.output.clone()));
                }
                let lines: Vec<&str> = run
                    .output
                    .lines()
                    .filter(|line| line.to_lowercase().contains(&needle))
                    .collect();
                (!lines.is_empty()).then(|| (at, run, lines.join("\n")))
            })
            .collect()
    }

    /// Folds every command, or unfolds them all when all are folded.
    pub fn fold_all(&mut self) {
        if self.all_folded() {
            self.folded.clear();
        } else {
            self.folded = (0..self.runs.len()).collect();
        }
    }

    pub fn all_folded(&self) -> bool {
        !self.runs.is_empty() && self.folded.len() >= self.runs.len()
    }

    /// Takes the shell's history, giving each command the newest report that names it.
    pub fn arrived(&mut self, rows: &[HistoryRow], done: &[Done]) {
        let mut left: Vec<&Done> = done.iter().collect();
        let mut runs: Vec<Run> = term_blocks::parse(rows, Kind::Shell, false)
            .into_iter()
            .filter(|block| block.kind == BlockKind::Command)
            .rev()
            .take(KEPT)
            .map(|block| {
                let title = block.title.trim_end_matches('…');
                let found = left.iter().rposition(|done| {
                    let words: Vec<&str> = done.command.split_whitespace().collect();
                    words.join(" ").starts_with(title)
                });
                let report = found.map(|at| left.remove(at));
                Run {
                    output: term_blocks::output_of(rows, &block, Kind::Shell),
                    command: report.map_or_else(|| block.title.clone(), |d| d.command.clone()),
                    exit: report.and_then(|d| d.exit),
                    duration_ms: report.map(|d| d.duration_ms),
                }
            })
            .collect();
        runs.reverse();
        self.runs = runs;
    }
}

/// Keeps a finished command, dropping the oldest past the cap.
pub fn keep(done: &mut Vec<Done>, finished: Done) {
    done.push(finished);
    let extra = done.len().saturating_sub(KEPT);
    done.drain(..extra);
}

/// While the focused pane's drawer shows commands and holds the keyboard, no key may reach a
/// shell; Escape goes back to the live one.
pub(crate) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let owner = app.panes.get(app.focused)?.snapshot.session;
    let drawer = app.drawers.by_pane.get_mut(&owner)?;
    if !(drawer.open && drawer.focused && drawer.commands.is_some()) {
        return None;
    }
    let escape = matches!(
        event,
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key::Named::Escape),
            ..
        }
    );
    if escape {
        drawer.commands = None;
    }
    Some(Task::none())
}

pub(super) fn of(app: &mut App, index: usize) -> Option<&mut Commands> {
    let owner = app.panes.get(index)?.snapshot.session;
    app.drawers.by_pane.get_mut(&owner)?.commands.as_mut()
}

pub(super) fn swap(app: &mut App, index: usize) -> Task<Msg> {
    let Some(owner) = app.panes.get(index).map(|pane| pane.snapshot.session) else {
        return Task::none();
    };
    app.focused = index;
    blur(app);
    let Some(drawer) = app.drawers.by_pane.get_mut(&owner) else {
        return Task::none();
    };
    drawer.focused = true;
    if drawer.commands.take().is_some() {
        return Task::none();
    }
    drawer.commands = Some(Commands::default());
    read_history(app, owner);
    iced::widget::operation::focus(iced::widget::Id::new("drawer-commands-filter"))
}

/// Asks for the shell's rows, when its commands are on screen.
pub(super) fn read_history(app: &mut App, owner: SessionId) {
    app.drawers.next += 1;
    let request = REQUESTS + app.drawers.next;
    let Some(drawer) = app.drawers.by_pane.get_mut(&owner) else {
        return;
    };
    let Some((session, commands)) = drawer.session.zip(drawer.commands.as_mut()) else {
        return;
    };
    commands.request = Some(request);
    app.send(Message::ReadHistory { session, request });
}
