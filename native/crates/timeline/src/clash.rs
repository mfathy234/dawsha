//! Whether two sessions changed one file, and whether they touched the same lines of it as it is now.

use crate::{locate_edits, EditChange, LocatableEdit, Located};
use std::collections::{BTreeMap, BTreeSet};

/// A line this short says too little to tell that one edit took out another's text.
const TELLING_CHARS: usize = 6;

/// One session's edits to one file, oldest first.
#[derive(Debug, Clone, Default)]
pub struct Writer {
    pub session: u64,
    pub edits: Vec<LocatableEdit>,
    /// When the session last committed.
    pub committed_at: Option<i64>,
}

/// What of the file is not committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uncommitted {
    Nothing,
    /// Not in git, or git cannot say.
    All,
    Lines(BTreeSet<usize>),
}

/// A session whose change is still in the file, or was written over by another.
#[derive(Debug, Clone, Default)]
pub struct Hold {
    pub session: u64,
    /// Its lines in the file as it is now; empty when they cannot be known.
    pub lines: BTreeSet<usize>,
    /// Line to the edit that wrote it.
    owners: BTreeMap<usize, usize>,
    /// The edit another session wrote over, and the line where the new text starts.
    lost: Option<(usize, Option<usize>)>,
    /// When it last edited the file.
    pub at: i64,
}

impl Hold {
    /// The edit to show for these shared lines, and the line it starts on.
    pub fn shown(&self, shared: &BTreeSet<usize>) -> (Option<usize>, Option<usize>) {
        if let Some((edit, start)) = self.lost {
            return (Some(edit), start);
        }
        let edit = shared
            .iter()
            .chain(&self.lines)
            .find_map(|line| self.owners.get(line).copied());
        let start = edit.and_then(|edit| first_line(&self.owners, edit));
        (edit, start)
    }
}

/// Two holds of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    pub first: usize,
    pub second: usize,
    pub shared: BTreeSet<usize>,
    /// Whether the lines of both are known.
    pub known: bool,
    /// The newest of the two sessions' edits.
    pub stamp: i64,
}

/// A warning the person put away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quiet {
    pub day: i64,
    pub stamp: i64,
}

impl Quiet {
    /// Quiet for the rest of its day, and after it until there is a newer change.
    pub fn hides(&self, day: i64, stamp: i64) -> bool {
        self.day == day || stamp <= self.stamp
    }
}

/// The name a file is compared by.
pub fn file_key(path: &str) -> String {
    let plain = path
        .strip_prefix(r"\\?\")
        .unwrap_or(path)
        .replace('\\', "/");
    if cfg!(windows) {
        plain.to_lowercase()
    } else {
        plain
    }
}

/// The files that two sessions or more edited, each with its writers. Edits come in as (session, file key, edit).
pub fn by_file(edits: Vec<(u64, String, LocatableEdit)>) -> BTreeMap<String, Vec<Writer>> {
    let mut files: BTreeMap<String, BTreeMap<u64, Writer>> = BTreeMap::new();
    for (session, file, edit) in edits {
        let writer = files.entry(file).or_default().entry(session).or_default();
        writer.session = session;
        writer.edits.push(edit);
    }
    files
        .into_iter()
        .filter(|(_, writers)| writers.len() > 1)
        .map(|(file, writers)| {
            let mut writers: Vec<Writer> = writers.into_values().collect();
            for writer in &mut writers {
                writer.edits.sort_by_key(|edit| edit.at);
            }
            (file, writers)
        })
        .collect()
}

fn first_line(owners: &BTreeMap<usize, usize>, edit: usize) -> Option<usize> {
    owners
        .iter()
        .find(|(_, owner)| **owner == edit)
        .map(|(line, _)| *line)
}

/// Whether nothing of what the edit wrote is in the file any more.
fn gone(file: &str, change: &EditChange) -> bool {
    !change.pieces.is_empty()
        && change.pieces.iter().all(|piece| {
            let text = piece.text.replace("\r\n", "\n");
            !file.contains(text.trim_matches('\n'))
        })
}

/// Whether `newer` took out text that `older` wrote.
fn wrote_over(newer: &EditChange, older: &EditChange) -> bool {
    if newer.whole {
        return true;
    }
    let taken: BTreeSet<&str> = newer
        .replaced
        .iter()
        .flat_map(|text| text.lines())
        .map(str::trim)
        .filter(|line| line.len() >= TELLING_CHARS)
        .collect();
    older
        .pieces
        .iter()
        .flat_map(|piece| piece.text.lines())
        .any(|line| taken.contains(line.trim()))
}

fn unknowable(change: Option<&EditChange>) -> bool {
    change.is_none_or(|change| change.pieces.is_empty() && !change.whole && !change.deleted)
}

/// The newest edit of the writer at `at` that another session wrote over, with that session's lines.
fn written_over(
    file: &str,
    at: usize,
    writers: &[Writer],
    located: &[Located],
) -> Option<(usize, BTreeSet<usize>)> {
    let writer = writers.get(at)?;
    for (index, edit) in writer.edits.iter().enumerate().rev() {
        let Some(change) = &edit.change else {
            continue;
        };
        if writer.committed_at.is_some_and(|done| done >= edit.at) || !gone(file, change) {
            continue;
        }
        let own = writer
            .edits
            .iter()
            .skip(index + 1)
            .filter_map(|later| later.change.as_ref())
            .any(|later| wrote_over(later, change));
        if own {
            continue;
        }
        let mut lines = BTreeSet::new();
        let others = writers
            .iter()
            .zip(located)
            .filter(|(other, _)| other.session != writer.session);
        for (other, found) in others {
            for (theirs, later) in other.edits.iter().enumerate() {
                let over = later.at >= edit.at
                    && later.change.as_ref().is_some_and(|c| wrote_over(c, change));
                if over {
                    let owned = found.owners.iter().filter(|(_, owner)| **owner == theirs);
                    lines.extend(owned.map(|(line, _)| *line));
                }
            }
        }
        if !lines.is_empty() {
            return Some((index, lines));
        }
    }
    None
}

/// The sessions whose change to the file still counts. `file` is None when it was too big to read.
pub fn holds(file: Option<&str>, dirty: &Uncommitted, writers: &[Writer]) -> Vec<Hold> {
    if *dirty == Uncommitted::Nothing {
        return Vec::new();
    }
    let file = file.map(|text| text.replace("\r\n", "\n"));
    let located: Vec<Located> = writers
        .iter()
        .map(|writer| {
            file.as_deref()
                .map(|text| locate_edits(text, &writer.edits))
                .unwrap_or_default()
        })
        .collect();
    let mut out = Vec::new();
    for (at, (writer, found)) in writers.iter().zip(&located).enumerate() {
        let newest = writer.edits.iter().map(|edit| edit.at).max().unwrap_or(0);
        let unknown = file.is_none()
            || !found.estimate.is_empty()
            || writer.edits.iter().any(|e| unknowable(e.change.as_ref()));
        let mut lines: BTreeSet<usize> = found.owners.keys().copied().collect();
        let over = file
            .as_deref()
            .and_then(|text| written_over(text, at, writers, &located));
        let lost = over.map(|(edit, theirs)| {
            let start = theirs.first().copied();
            lines.extend(theirs);
            (edit, start)
        });
        if let Uncommitted::Lines(changed) = dirty {
            lines.retain(|line| changed.contains(line));
        }
        let committed = writer.committed_at.is_some_and(|done| done >= newest);
        if lines.is_empty() && (!unknown || committed) {
            continue;
        }
        out.push(Hold {
            session: writer.session,
            lines,
            owners: found.owners.clone(),
            lost,
            at: newest,
        });
    }
    out
}

/// Every pair of holds, the ones that share lines first.
pub fn clashes(holds: &[Hold]) -> Vec<Clash> {
    let mut out = Vec::new();
    for (first, a) in holds.iter().enumerate() {
        for (second, b) in holds.iter().enumerate().skip(first + 1) {
            out.push(Clash {
                first,
                second,
                shared: a.lines.intersection(&b.lines).copied().collect(),
                known: !a.lines.is_empty() && !b.lines.is_empty(),
                stamp: a.at.max(b.at),
            });
        }
    }
    out.sort_by_key(|clash| clash.shared.is_empty());
    out
}

/// "line 4" or "lines 4 to 9", for the first run of lines.
pub fn line_words(lines: &BTreeSet<usize>) -> String {
    let Some(&first) = lines.first() else {
        return String::new();
    };
    let mut last = first;
    while lines.contains(&(last + 1)) {
        last += 1;
    }
    let run = if first == last {
        format!("line {first}")
    } else {
        format!("lines {first} to {last}")
    };
    if lines.last() == Some(&last) {
        run
    } else {
        format!("{run} and others")
    }
}

/// The new side's line numbers of a diff made with no context lines.
pub fn diff_lines(diff: &str) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    for header in diff.lines().filter(|line| line.starts_with("@@ ")) {
        let Some(new) = header.split(' ').find_map(|part| part.strip_prefix('+')) else {
            continue;
        };
        let (from, count) = new.split_once(',').unwrap_or((new, "1"));
        let (Ok(from), Ok(count)) = (from.parse::<usize>(), count.parse::<usize>()) else {
            continue;
        };
        // Lines only taken out leave the two lines around the gap.
        let end = if count == 0 { from + 2 } else { from + count };
        lines.extend(from..end);
    }
    lines
}
