//! The person's side of Knowledge, off the window's thread: one change to a project's facts, then everything the
//! screens show of that project, read again.

use crate::knowledge_settings::KnowledgeSettings;
use dawsha_core::local_path::{is_local, stays_local};
use dawsha_knowledge::{doubt, place, start, Draft, Entry, Error, Fact, State, Store};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// What a job works on.
#[derive(Debug, Clone)]
pub struct Scope {
    /// Where the facts are kept.
    pub folder: PathBuf,
    /// The folder of the project asked for.
    pub project: String,
    /// The added projects.
    pub projects: Vec<String>,
    /// The person's home folder, which is never a project.
    pub home: Option<PathBuf>,
    pub settings: KnowledgeSettings,
    /// The fact whose history is wanted.
    pub selected: Option<i64>,
    pub now: i64,
}

/// What the person asked to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Read,
    Add(Draft, bool),
    Edit(i64, Draft),
    Keep(i64),
    /// Keep every one of these that agents suggested.
    KeepAll(Vec<i64>),
    Decline(i64),
    StillTrue(i64),
    Pin(i64, bool),
    Remove(i64),
    Restore(i64),
    Undo(i64),
    EmptyBin,
    /// Delete every fact of the project with this key; refused when the folder now belongs to another.
    DeleteProject(String),
}

/// One fact as a screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub fact: Fact,
    pub doubt: Option<String>,
    /// Linked files that changed since the fact was confirmed.
    pub changed: Vec<String>,
    /// It is among the facts given to a session at its start.
    pub at_start: bool,
    /// The title of the kept fact this one retires when it is kept.
    pub replaces: Option<String>,
}

/// Another added project, and whether it may read this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Other {
    pub key: String,
    pub name: String,
    pub allowed: bool,
}

/// Everything shown of one project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    pub key: String,
    pub name: String,
    pub root: PathBuf,
    /// Waiting and kept facts, the newest first.
    pub rows: Vec<Row>,
    pub bin: Vec<Row>,
    /// Characters of the text a session is given at its start.
    pub start_letters: usize,
    pub history: Vec<Entry>,
    pub others: Vec<Other>,
}

/// What every refresh reports beside the views.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totals {
    /// Proposals waiting in all projects.
    pub waiting: usize,
    /// The key of each added project's folder.
    pub keys: HashMap<String, String>,
    /// The facts a new session of each project starts with, by the project's key.
    pub starts: HashMap<String, Vec<i64>>,
    /// How many facts each project holds, the bin counted, by the project's key.
    pub counts: HashMap<String, usize>,
    /// How many suggestions wait in each project, by the project's key.
    pub waits: HashMap<String, usize>,
}

/// The name a project is shown and asked for by.
pub fn name_of(folder: &str) -> String {
    let folder = folder.trim_end_matches(['\\', '/']);
    let last = folder.rsplit(['\\', '/']).next().unwrap_or(folder);
    last.to_owned()
}

/// The project of a folder: the main checkout of its repository, else the added project that holds it.
/// A repository at the home folder or above it makes no project of the folders under it.
pub fn place_of(folder: &str, projects: &[String], home: Option<&Path>) -> place::Place {
    let wide = |at: &place::Place| place::too_wide(&at.key, home);
    let found = place::place(folder);
    let dot = found.checkout.join(".git");
    if !wide(&found) && is_local(&dot) && stays_local(&dot) && dot.exists() {
        return found;
    }
    let held = crate::agent_control::rules::project_for_folder(projects, folder)
        .map(place::place)
        .filter(|at| !wide(at));
    held.unwrap_or_else(|| place::Place {
        key: place::key(folder),
        root: PathBuf::from(folder),
        checkout: PathBuf::from(folder),
    })
}

/// Writes the text a project's next Claude session starts with, or takes it away.
pub fn refresh_start(
    store: &Store,
    folder: &Path,
    project: &str,
    root: &Path,
    settings: &KnowledgeSettings,
    now: i64,
) -> Result<Vec<i64>, String> {
    let _one = start::lock();
    let file = start::file(folder, project);
    let (given, written) = if settings.give_at_start && settings.is_on(project) {
        let given = store.start(project, root, now).map_err(said)?;
        (given.ids, start::write(&file, &given.text))
    } else {
        (Vec::new(), start::remove(&file))
    };
    written
        .map(|()| given)
        .map_err(|error| format!("The facts for new sessions could not be written: {error}"))
}

fn said(error: Error) -> String {
    error.to_string()
}

fn change(
    store: &mut Store,
    project: &str,
    root: &Path,
    action: &Action,
    now: i64,
) -> Result<(), Error> {
    let mask = &crate::ask_mask::mask_secrets;
    match action {
        Action::Read => Ok(()),
        Action::Add(draft, pinned) => {
            let id = store.add(project, root, draft, mask, now)?;
            // A new fact starts marked for the start; the form's empty box takes the mark away.
            match pinned {
                true => Ok(()),
                false => store.pin(project, id, false, now),
            }
        }
        Action::Edit(id, draft) => store.edit(project, root, *id, draft, mask, now),
        Action::Keep(id) => store.keep(project, *id, now),
        // One that is refused does not hold back the rest.
        Action::KeepAll(ids) => ids
            .iter()
            .map(|id| store.keep(project, *id, now))
            .fold(Ok(()), Result::and),
        Action::Decline(id) => store.decline(project, *id, now),
        Action::StillTrue(id) => store.still_true(project, root, *id, now),
        Action::Pin(id, pinned) => store.pin(project, *id, *pinned, now),
        Action::Remove(id) => store.remove(project, *id, now),
        Action::Restore(id) => store.restore(project, *id, now),
        Action::Undo(entry) => store.undo(project, *entry, now),
        Action::EmptyBin => store.empty_bin(project),
        Action::DeleteProject(_) => store.delete_project(project).map(|_| ()),
    }
}

fn others(scope: &Scope, key: &str) -> Vec<Other> {
    let mut seen = vec![key.to_owned()];
    let mut others = Vec::new();
    for folder in &scope.projects {
        let other = place_of(folder, &scope.projects, scope.home.as_deref()).key;
        if seen.contains(&other) || place::too_wide(&other, scope.home.as_deref()) {
            continue;
        }
        others.push(Other {
            name: name_of(folder),
            allowed: scope.settings.may_read(&other, key),
            key: other.clone(),
        });
        seen.push(other);
    }
    others
}

fn view(store: &Store, scope: &Scope, at: &place::Place) -> Result<View, String> {
    let given = store.start(&at.key, &at.root, scope.now).map_err(said)?;
    let all = store.facts(&at.key).map_err(said)?;
    let titles: HashMap<i64, String> = all
        .iter()
        .filter(|fact| fact.state == State::Kept)
        .map(|fact| (fact.id, fact.title.clone()))
        .collect();
    let row = |fact: Fact| {
        let files = doubt::files(&fact.files, &at.root);
        Row {
            replaces: fact.replaces.and_then(|id| titles.get(&id).cloned()),
            doubt: doubt::reason(&fact, &files, scope.now),
            changed: files.changed,
            at_start: given.ids.contains(&fact.id),
            fact,
        }
    };
    let (bin, rows) = all
        .clone()
        .into_iter()
        .filter(|fact| fact.state != State::Replaced)
        .map(row)
        .partition(|row: &Row| row.fact.state == State::Removed);
    let history = match scope.selected {
        Some(id) => store.history(&at.key, id).map_err(said)?,
        None => Vec::new(),
    };
    Ok(View {
        name: name_of(&at.root.to_string_lossy()),
        others: others(scope, &at.key),
        key: at.key.clone(),
        root: at.root.clone(),
        rows,
        bin,
        start_letters: given.text.chars().count(),
        history,
    })
}

/// A view, and why the change was refused when it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub view: View,
    pub refused: Option<String>,
    pub waiting: usize,
}

const MOVED: &str = "This folder now belongs to another project. Nothing was deleted.";

/// Makes the change and reads the project again. A refused change leaves everything as it was.
pub fn run(scope: &Scope, action: &Action) -> Result<Done, String> {
    let at = place_of(&scope.project, &scope.projects, scope.home.as_deref());
    let mut store = Store::open(&scope.folder).map_err(said)?;
    let wide = place::too_wide(&at.key, scope.home.as_deref());
    let delete = matches!(action, Action::DeleteProject(_));
    let moved = matches!(action, Action::DeleteProject(key) if *key != at.key);
    let refused = match (moved, wide && !delete) {
        (true, _) => Some(MOVED.to_string()),
        (false, true) => Some(place::NOT_A_PROJECT.to_string()),
        (false, false) => change(&mut store, &at.key, &at.root, action, scope.now)
            .err()
            .map(said),
    };
    if *action != Action::Read && refused.is_none() && !wide {
        refresh_start(
            &store,
            &scope.folder,
            &at.key,
            &at.root,
            &scope.settings,
            scope.now,
        )?;
    }
    Ok(Done {
        view: view(&store, scope, &at)?,
        refused,
        waiting: store.waiting().map_err(said)?,
    })
}

/// Tidies the store and rewrites the start text of every project that has facts.
pub fn refresh_all(scope: &Scope) -> Result<Totals, String> {
    let mut store = Store::open(&scope.folder).map_err(said)?;
    store.sweep(scope.now).map_err(said)?;
    start::write(&start::empty_file(&scope.folder), &start::empty().text)
        .map_err(|error| format!("The facts for new sessions could not be written: {error}"))?;
    let mut starts = HashMap::new();
    let mut counts = HashMap::new();
    let mut waits = HashMap::new();
    for project in store.projects().map_err(said)? {
        let root = PathBuf::from(&project);
        let given = refresh_start(
            &store,
            &scope.folder,
            &project,
            &root,
            &scope.settings,
            scope.now,
        )?;
        let held = store.facts(&project).map_err(said)?;
        let count = held.iter().filter(|f| f.state != State::Replaced).count();
        let waiting = held.iter().filter(|f| f.state == State::Waiting).count();
        waits.insert(project.clone(), waiting);
        counts.insert(project.clone(), count);
        starts.insert(project, given);
    }
    Ok(Totals {
        starts,
        counts,
        waits,
        waiting: store.waiting().map_err(said)?,
        keys: scope
            .projects
            .iter()
            .map(|folder| {
                let at = place_of(folder, &scope.projects, scope.home.as_deref());
                (folder.clone(), at.key)
            })
            .collect(),
    })
}
