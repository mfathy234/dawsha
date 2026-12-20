//! The files a session wrote, worked out from its timeline events: the Session tab's Outputs list, as in the Electron app.

use dawsha_timeline::timeline::{basename, relative_path, EditStatus, TimelineEvent, TimelineKind};
use std::collections::{HashMap, HashSet};

/// Whether a session created a file or changed one that already existed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    /// The session wrote the whole file and had not read it before.
    New,
    /// The session changed a file it had read or that was there before.
    Edited,
}

impl OutputKind {
    /// The word the list shows for this kind.
    pub fn label(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Edited => "edited",
        }
    }
}

/// One file a session wrote, with the last time it did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOutput {
    /// The path relative to the project folder, or the full path when the file lies outside it.
    pub path: String,
    /// The last path segment.
    pub name: String,
    /// The folder the file sits in; empty for a file at the top of the project.
    pub folder: String,
    /// Whether the file is new or was edited.
    pub kind: OutputKind,
    /// Milliseconds since the epoch of the session's last write to it.
    pub at: i64,
    /// True when the file is inside the project, so it can be opened there.
    pub in_project: bool,
}

#[derive(Debug, Clone)]
struct Written {
    kind: OutputKind,
    at: i64,
    path: String,
    deleted: bool,
}

/// The files a session wrote, newest first, from its events. A file counts as new when the first thing the session did to
/// it was write the whole file and it had not read the file before. A file the session deleted last is left out.
pub fn session_outputs(events: &[TimelineEvent], base: &str) -> Vec<SessionOutput> {
    let mut read: HashSet<String> = HashSet::new();
    let mut order: Vec<Written> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for event in events {
        if event.kind == TimelineKind::Read {
            for path in event.paths.iter().flatten() {
                read.insert(key_of(&relative_path(path, base)));
            }
            continue;
        }
        let Some(raw) = event.path.as_deref() else {
            continue;
        };
        if event.kind != TimelineKind::Edit || event.edit_status == Some(EditStatus::Failed) {
            continue;
        }
        let path = relative_path(raw, base);
        let key = key_of(&path);
        let deleted = event.change.as_ref().is_some_and(|change| change.deleted);
        let earlier = index.get(&key).and_then(|at| order.get(*at)).cloned();
        let created = match &earlier {
            Some(before) => before.kind == OutputKind::New,
            None => {
                event.change.as_ref().is_some_and(|change| change.whole)
                    && !deleted
                    && !read.contains(&key)
            }
        };
        let written = Written {
            kind: if created {
                OutputKind::New
            } else {
                OutputKind::Edited
            },
            at: event.at.max(earlier.as_ref().map_or(0, |before| before.at)),
            path,
            deleted,
        };
        match index.get(&key) {
            Some(&slot) => order[slot] = written,
            None => {
                index.insert(key, order.len());
                order.push(written);
            }
        }
    }
    let mut outputs: Vec<SessionOutput> = order
        .into_iter()
        .filter(|entry| !entry.deleted)
        .map(to_output)
        .collect();
    outputs.sort_by_key(|output| std::cmp::Reverse(output.at));
    outputs
}

fn to_output(entry: Written) -> SessionOutput {
    let folder = match entry.path.rsplit_once('/') {
        Some((folder, _)) if !folder.is_empty() => folder.to_string(),
        _ => String::new(),
    };
    SessionOutput {
        name: basename(&entry.path).to_string(),
        folder,
        in_project: !is_absolute(&entry.path),
        path: entry.path,
        kind: entry.kind,
        at: entry.at,
    }
}

fn key_of(path: &str) -> String {
    path.to_lowercase()
}

fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    let drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/';
    drive || path.starts_with('/') || path.starts_with('\\')
}
