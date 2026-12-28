//! The Clean up page's rows and sentences: leftovers grouped as the list shows them.

use dawsha_workspace::leftovers::{LeftKind, Leftover, Measured, Note};
use dawsha_workspace::{format_size, is_preset_worktree};
use std::collections::{HashMap, HashSet};

const GB: f64 = 1024.0 * 1024.0 * 1024.0;
const DAY: i64 = 86_400;

/// One line of the list: a worktree, one kind of build folder of a project, or all finished branches.
#[derive(Debug, Clone)]
pub struct Row {
    pub kind: LeftKind,
    pub name: String,
    pub project: String,
    pub note: String,
    pub locked: bool,
    pub items: Vec<Leftover>,
    /// None while a folder is still being measured.
    pub bytes: Option<u64>,
    /// The session that suggested it.
    pub suggested: Option<String>,
}

impl Row {
    pub fn ids(&self) -> Vec<String> {
        self.items.iter().map(|item| item.id.clone()).collect()
    }

    pub fn ticked(&self, ticks: &HashSet<String>) -> bool {
        !self.locked && self.items.iter().all(|item| ticks.contains(&item.id))
    }

    /// "node_modules, 6 copies, demo-project".
    pub fn line(&self) -> String {
        format!("{}, {}", self.name, self.project)
    }

    pub fn size_text(&self) -> String {
        match (self.kind, self.bytes) {
            (LeftKind::Branch, _) => String::new(),
            (_, Some(0)) => String::new(),
            (_, Some(bytes)) => size(bytes),
            (_, None) => "…".into(),
        }
    }

    /// Every folder or branch behind a row that stands for more than one, or for one inside a project.
    pub fn members(&self) -> Vec<String> {
        match self.kind {
            LeftKind::Worktree | LeftKind::Build => {
                self.items.iter().map(|item| item.path.clone()).collect()
            }
            LeftKind::Branch => self
                .items
                .iter()
                .map(|item| format!("{}: {}", label(&item.project), item.name))
                .collect(),
        }
    }
}

pub fn label(folder: &str) -> String {
    crate::recent::label(folder)
}

/// "3.1 GB"; small folders in smaller units.
pub fn size(bytes: u64) -> String {
    let gigabytes = bytes as f64 / GB;
    if gigabytes >= 0.1 {
        format!("{gigabytes:.1} GB")
    } else {
        format_size(bytes, false)
    }
}

/// "38 GB".
pub fn whole_size(bytes: u64) -> String {
    let gigabytes = bytes as f64 / GB;
    if gigabytes >= 10.0 {
        format!("{gigabytes:.0} GB")
    } else {
        size(bytes)
    }
}

/// The size of one item; a branch and a folder that is gone take nothing.
pub fn bytes_of(item: &Leftover, sizes: &HashMap<String, Measured>) -> Option<u64> {
    if item.path.is_empty() || item.note == Note::Gone {
        return Some(0);
    }
    sizes.get(&item.path).map(|measured| measured.bytes)
}

/// Why an item is locked: what listing said, else what measuring found.
pub fn lock_of(item: &Leftover, sizes: &HashMap<String, Measured>) -> Option<String> {
    item.lock.clone().or_else(|| {
        let found = sizes.get(&item.path)?.lock()?;
        Some(found.to_string())
    })
}

fn merged_words(at: i64, now: i64) -> String {
    let day = |seconds: i64| {
        let offset = i64::from(chrono::Local::now().offset().local_minus_utc());
        (seconds + offset).div_euclid(DAY)
    };
    match day(now) - day(at) {
        _ if at == 0 => "Merged".into(),
        i64::MIN..=0 => "Merged today".into(),
        1 => "Merged yesterday".into(),
        days => format!("Merged {days} days ago"),
    }
}

fn note_words(note: &Note, many: bool, now: i64) -> String {
    match note {
        Note::Merged(at) => merged_words(*at, now),
        Note::Pushed => "Pushed, not merged".into(),
        Note::Gone => "The folder is gone".into(),
        Note::Rebuild => "Can be built again".into(),
        Note::Reinstall => "Can be installed again".into(),
        Note::MergedInto(base) if many => format!("All merged into {base}"),
        Note::MergedInto(base) => format!("Merged into {base}"),
    }
}

fn build_name(name: &str) -> &str {
    match name {
        "bin" | "obj" => "bin and obj",
        other => other,
    }
}

/// What items share when they stand on one row.
fn group_of(item: &Leftover, lock: Option<&String>) -> String {
    match item.kind {
        LeftKind::Worktree => item.id.clone(),
        LeftKind::Build => format!("{}\0{}\0{lock:?}", item.project, build_name(&item.name)),
        LeftKind::Branch => "branches".into(),
    }
}

fn name_of(kind: LeftKind, items: &[Leftover]) -> String {
    let first = items.first().map_or("", |item| item.name.as_str());
    match kind {
        LeftKind::Worktree => first.to_string(),
        LeftKind::Build if first == "bin" || first == "obj" => "bin and obj".into(),
        LeftKind::Build if items.len() > 1 => format!("{first}, {} copies", items.len()),
        LeftKind::Build => first.to_string(),
        LeftKind::Branch if items.len() > 1 => format!("{} branches", items.len()),
        LeftKind::Branch => first.to_string(),
    }
}

fn projects_of(items: &[Leftover]) -> String {
    let mut names: Vec<String> = Vec::new();
    for item in items {
        // A worktree made for a session is named after the project it came from.
        let folder = if is_preset_worktree(&item.project) {
            &item.repo
        } else {
            &item.project
        };
        let name = label(folder);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(", ")
}

/// The rows in the order of the list: by section, the ones that can go before the locked ones.
pub fn rows<'a>(
    items: impl Iterator<Item = &'a Leftover>,
    sizes: &HashMap<String, Measured>,
    suggested: &HashMap<String, String>,
    now: i64,
) -> Vec<Row> {
    let mut groups: Vec<(String, Option<String>, Vec<Leftover>)> = Vec::new();
    for item in items {
        let lock = lock_of(item, sizes);
        let key = group_of(item, lock.as_ref());
        match groups.iter_mut().find(|group| group.0 == key) {
            Some(group) => group.2.push(item.clone()),
            None => groups.push((key, lock, vec![item.clone()])),
        }
    }
    let mut rows: Vec<Row> = groups
        .into_iter()
        .filter_map(|(_, lock, items)| {
            let first = items.first()?;
            let (kind, many) = (first.kind, items.len() > 1);
            let note = lock
                .clone()
                .unwrap_or_else(|| note_words(&first.note, many, now));
            Some(Row {
                kind,
                name: name_of(kind, &items),
                project: projects_of(&items),
                note,
                locked: lock.is_some(),
                bytes: items.iter().map(|item| bytes_of(item, sizes)).sum(),
                suggested: items
                    .iter()
                    .find_map(|item| suggested.get(&item.id).cloned()),
                items,
            })
        })
        .collect();
    rows.sort_by_key(|row| {
        let section = match row.kind {
            LeftKind::Worktree => 0,
            LeftKind::Build => 1,
            LeftKind::Branch => 2,
        };
        (section, row.locked)
    });
    rows
}

/// "Two", for the sentence after a delete.
pub fn counted(number: usize) -> String {
    const WORDS: [&str; 10] = [
        "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
    ];
    number
        .checked_sub(1)
        .and_then(|at| WORDS.get(at))
        .map_or_else(|| number.to_string(), |word| (*word).to_string())
}
