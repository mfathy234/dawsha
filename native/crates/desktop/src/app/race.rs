//! Saved shared-task starts and their session state.

use super::{start_flow, App, Msg, LAUNCHERS};
use crate::app::start_flow::Launch;
use crate::model_list::Choice;
use crate::race::{AgentSlot, RaceEntry, RaceRecord, RaceState};
use iced::Task;

#[derive(Debug, Default)]
pub struct Races {
    pub records: Vec<RaceRecord>,
    pub compare: Option<String>,
    pub stats_request: u64,
    pub stats: std::collections::HashMap<String, Vec<Option<crate::race::DiffStats>>>,
    pub cleanup: Option<CleanupDialog>,
    pub cleanup_request: u64,
}

#[derive(Debug, Clone, Default)]
pub struct CleanupDialog {
    pub id: String,
    pub rows: Option<Vec<crate::race::CleanupRow>>,
    pub busy: bool,
    pub done: bool,
    pub error: Option<String>,
    pub request: u64,
}

#[derive(Debug, Clone)]
pub enum RaceMsg {
    Loaded(Vec<RaceRecord>),
    Made(Result<RaceRecord, String>),
    Compare(String),
    CloseCompare,
    RefreshStats,
    StatsLoaded(String, u64, Vec<Option<crate::race::DiffStats>>),
    Keep(String, usize),
    Open(String, usize),
    AskRemove(String),
    CleanupLoaded(String, u64, Result<Vec<crate::race::CleanupRow>, String>),
    RemoveOthers(String),
    Removed(String, u64, Vec<crate::race::CleanupRow>),
    CancelRemove,
}

/// Loads saved records outside the window thread.
pub fn load() -> Vec<RaceRecord> {
    let folder = dawsha_supervisor::paths::data_dir().join("races");
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .filter_map(|path| match crate::race::load(&path) {
            Ok(record) => Some(record),
            Err(reason) => {
                eprintln!("Could not load a saved race: {reason}");
                None
            }
        })
        .collect()
}

pub fn loaded(app: &mut App, records: Vec<RaceRecord>) {
    app.races.records = records;
    refresh(app);
    forget_gone(app);
}

fn forget_gone(app: &mut App) {
    let gone = app
        .races
        .records
        .iter()
        .filter(|record| {
            !record.entries.iter().any(|entry| {
                let path = std::path::Path::new(&entry.folder);
                (!entry.folder.is_empty()
                    && dawsha_core::local_path::is_local(path)
                    && dawsha_core::local_path::stays_local(path)
                    && path.is_dir())
                    || app.panes.iter().any(|pane| entry_matches_pane(entry, pane))
            })
        })
        .map(|record| record.id.clone())
        .collect::<Vec<_>>();
    if gone.is_empty() {
        return;
    }
    app.races
        .records
        .retain(|record| !gone.contains(&record.id));
    app.races.stats.retain(|id, _| !gone.contains(id));
    for id in gone {
        if let Ok(path) = crate::race::record_path(&id) {
            if dawsha_core::local_path::is_local(&path)
                && dawsha_core::local_path::stays_local(&path)
            {
                if let Err(reason) = std::fs::remove_file(path) {
                    if reason.kind() != std::io::ErrorKind::NotFound {
                        eprintln!("Could not forget an empty race: {reason}");
                    }
                }
            }
        }
    }
}

fn stats_are_current(open_id: Option<&str>, current: u64, result_id: &str, request: u64) -> bool {
    open_id == Some(result_id) && current == request
}

/// Finds the saved race containing a session and its entry index.
pub fn of(app: &App, session: dawsha_core::ids::SessionId) -> Option<(&RaceRecord, usize)> {
    app.races.records.iter().find_map(|record| {
        record
            .entries
            .iter()
            .position(|entry| {
                app.panes
                    .iter()
                    .find(|pane| pane.snapshot.session == session)
                    .is_some_and(|pane| entry_matches_pane(entry, pane))
            })
            .map(|index| (record, index))
    })
}

fn entry_matches_pane(entry: &RaceEntry, pane: &crate::pane::Pane) -> bool {
    !entry.folder.is_empty()
        && pane.kind == entry.kind
        && super::worktree_flow::pane_in_folder(pane, &entry.folder)
}

pub fn update(app: &mut App, message: RaceMsg) -> Task<Msg> {
    match message {
        RaceMsg::Loaded(records) => loaded(app, records),
        RaceMsg::Made(result) => made_new(app, result),
        RaceMsg::Compare(id) => {
            app.races.compare = Some(id.clone());
            return stats(app, id);
        }
        RaceMsg::CloseCompare => app.races.compare = None,
        RaceMsg::RefreshStats => {
            if let Some(id) = app.races.compare.clone() {
                return stats(app, id);
            }
        }
        RaceMsg::StatsLoaded(id, request, values) => {
            if stats_are_current(
                app.races.compare.as_deref(),
                app.races.stats_request,
                &id,
                request,
            ) {
                app.races.stats.insert(id, values);
            }
        }
        RaceMsg::Keep(id, index) => {
            if let Some(record) = app.races.records.iter_mut().find(|record| record.id == id) {
                if let Err(reason) = crate::race::keep_one(record, index) {
                    app.status = reason;
                } else if let Err(reason) = crate::race::save_record(record) {
                    app.status = reason;
                }
            }
        }
        RaceMsg::Open(id, index) => return open_entry(app, &id, index),
        RaceMsg::AskRemove(id) => return ask_remove(app, id),
        RaceMsg::CleanupLoaded(id, request, result) => {
            if let Some(dialog) = app.races.cleanup.as_mut() {
                if dialog.id == id && dialog.request == request {
                    match result {
                        Ok(rows) => {
                            dialog.busy = false;
                            dialog.rows = Some(rows);
                        }
                        Err(reason) => {
                            dialog.busy = false;
                            dialog.error = Some(reason);
                        }
                    }
                }
            }
        }
        RaceMsg::RemoveOthers(id) => return remove_others(app, &id),
        RaceMsg::Removed(id, request, rows) => {
            if let Some(dialog) = app.races.cleanup.as_mut() {
                if dialog.id == id && dialog.request == request {
                    dialog.rows = Some(rows);
                    dialog.busy = false;
                    dialog.done = true;
                }
            }
        }
        RaceMsg::CancelRemove => app.races.cleanup = None,
    }
    Task::none()
}

fn open_folders(app: &App) -> Vec<String> {
    app.panes
        .iter()
        .filter_map(|pane| pane.launch.as_ref().map(|launch| launch.cwd.clone()))
        .collect()
}

fn ask_remove(app: &mut App, id: String) -> Task<Msg> {
    let Some(record) = app.races.records.iter().find(|record| record.id == id) else {
        return Task::none();
    };
    if !record.entries.iter().any(|entry| entry.kept) {
        return Task::none();
    }
    app.races.cleanup_request = app.races.cleanup_request.saturating_add(1);
    let request = app.races.cleanup_request;
    let repo = record.repo.clone();
    let entries = record.entries.clone();
    let opened = open_folders(app);
    app.races.cleanup = Some(CleanupDialog {
        id: id.clone(),
        rows: None,
        busy: true,
        done: false,
        error: None,
        request,
    });
    crate::work::perform(
        async move { crate::race::cleanup_rows(&repo, &entries, &opened) },
        move |result| Msg::Race(RaceMsg::CleanupLoaded(id, request, result)),
    )
}

fn remove_others(app: &mut App, id: &str) -> Task<Msg> {
    {
        let Some(dialog) = app.races.cleanup.as_mut() else {
            return Task::none();
        };
        if dialog.id != id
            || dialog.busy
            || dialog.done
            || !dialog
                .rows
                .as_ref()
                .is_some_and(|rows| rows.iter().any(|row| row.safe))
        {
            return Task::none();
        }
        app.races.cleanup_request = app.races.cleanup_request.saturating_add(1);
        dialog.request = app.races.cleanup_request;
        dialog.busy = true;
    }
    let request = app.races.cleanup_request;
    let Some(record) = app
        .races
        .records
        .iter()
        .find(|record| record.id == id)
        .cloned()
    else {
        return Task::none();
    };
    let opened = open_folders(app);
    let id = id.to_string();
    crate::work::perform(
        async move { crate::race::remove_others(&record, &opened) },
        move |rows| Msg::Race(RaceMsg::Removed(id, request, rows)),
    )
}

fn stats(app: &mut App, id: String) -> Task<Msg> {
    let Some(record) = app.races.records.iter().find(|record| record.id == id) else {
        return Task::none();
    };
    app.races.stats_request = app.races.stats_request.saturating_add(1);
    let request = app.races.stats_request;
    let entries = record.entries.clone();
    let start = record.start_commit.clone();
    crate::work::perform(
        async move {
            entries
                .iter()
                .map(|entry| match crate::race::diff_stats(entry, &start) {
                    Ok(stats) => Some(stats),
                    Err(_) => {
                        eprintln!("Could not read race comparison stats.");
                        None
                    }
                })
                .collect::<Vec<_>>()
        },
        move |values| Msg::Race(RaceMsg::StatsLoaded(id, request, values)),
    )
}

fn open_entry(app: &mut App, id: &str, index: usize) -> Task<Msg> {
    let Some(record) = app.races.records.iter().find(|record| record.id == id) else {
        return Task::none();
    };
    let Some(entry) = record.entries.get(index) else {
        return Task::none();
    };
    if let Some(pane_index) = app
        .panes
        .iter()
        .position(|pane| entry_matches_pane(entry, pane))
    {
        app.focused = pane_index;
        app.races.compare = None;
        return super::update(app, Msg::Sessions(super::sessions::SessionsMsg::Show));
    }
    let folder = match super::resume::checked_folder(&entry.folder) {
        Ok(folder) => folder,
        Err(reason) => {
            app.status = reason;
            return Task::none();
        }
    };
    let launch = Launch {
        index: LAUNCHERS
            .iter()
            .position(|(kind, ..)| *kind == entry.kind)
            .unwrap_or(0),
        folder: entry.folder.clone(),
        kind: entry.kind,
        chat: None,
        full_access: false,
        account: super::own_account::picked(None),
        prompt: Some(record.task.clone()),
        model: None,
    };
    app.races.compare = None;
    let shown = start_flow::show_sessions(app);
    start_flow::launch(app, launch, folder, false);
    shown
}

pub fn start_from_new(app: &mut App) -> Task<Msg> {
    let Some(dialog) = app.start.new.as_ref() else {
        return Task::none();
    };
    let task = dialog.race_task.text().trim().to_string();
    if task.is_empty() || dialog.race_busy {
        return Task::none();
    }
    let Some(project) = super::start_new::matches(app, &dialog.query)
        .into_iter()
        .nth(dialog.selected)
    else {
        return Task::none();
    };
    let Ok(folder) = super::resume::checked_folder(&project.folder) else {
        if let Some(dialog) = app.start.new.as_mut() {
            dialog.race_error = Some("The project folder is not usable.".into());
        }
        return Task::none();
    };
    if app.link.is_none() {
        if let Some(dialog) = app.start.new.as_mut() {
            dialog.race_error = Some("Not connected to the session supervisor.".into());
        }
        return Task::none();
    }
    let slots = dialog
        .race_agents
        .iter()
        .map(|slot| AgentSlot {
            name: slot.kind.label().to_string(),
            kind: slot.kind,
            model: slot.model.as_ref().map(|model| model.id.clone()),
        })
        .collect::<Vec<_>>();
    let id = crate::worktree_launch::short_id(std::time::SystemTime::now());
    if let Some(dialog) = app.start.new.as_mut() {
        dialog.race_busy = true;
        dialog.race_error = None;
    }
    crate::work::perform(
        async move { crate::race::create_saved_race(id, &folder, &task, &slots, "HEAD") },
        |result| Msg::Race(RaceMsg::Made(result)),
    )
}

pub fn made_new(app: &mut App, result: Result<RaceRecord, String>) -> Task<Msg> {
    let record = match result {
        Ok(record) => record,
        Err(reason) => {
            if let Some(dialog) = app.start.new.as_mut() {
                dialog.race_busy = false;
                dialog.race_error = Some(reason);
            }
            return Task::none();
        }
    };
    if record
        .entries
        .iter()
        .all(|entry| entry.state == RaceState::Failed)
    {
        if let Some(dialog) = app.start.new.as_mut() {
            dialog.race_busy = false;
            dialog.race_error = record
                .entries
                .iter()
                .find_map(|entry| entry.failure.clone());
        }
        return Task::none();
    }
    let account = app
        .start
        .new
        .as_ref()
        .and_then(|dialog| dialog.account.clone());
    let chat = app.start.new.as_ref().and_then(|dialog| dialog.chat);
    app.races.records.push(record.clone());
    app.start.new = None;
    let shown = start_flow::show_sessions(app);
    for entry in &record.entries {
        if entry.state != RaceState::Starting || entry.folder.is_empty() {
            continue;
        }
        let Some(index) = LAUNCHERS
            .iter()
            .position(|(known, ..)| *known == entry.kind)
        else {
            continue;
        };
        let model = entry.model.as_ref().and_then(|id| {
            let maker = crate::model_list::maker_of(entry.kind, false);
            app.models
                .now()
                .models
                .into_iter()
                .find(|model| model.maker == maker && model.id == *id)
                .map(|model| Choice {
                    model,
                    effort: None,
                })
        });
        let launch = Launch {
            index,
            folder: entry.folder.clone(),
            kind: entry.kind,
            chat,
            full_access: false,
            account: super::own_account::picked(account.clone()),
            prompt: Some(record.task.clone()),
            model,
        };
        start_flow::launch(app, launch, entry.folder.clone(), true);
    }
    refresh(app);
    shown
}

/// Reconnects saved entries to their panes and writes changed states.
pub fn refresh(app: &mut App) {
    for record in &mut app.races.records {
        let mut changed = false;
        for entry in &mut record.entries {
            let pane = app
                .panes
                .iter()
                .find(|pane| entry_matches_pane(entry, pane));
            let state = match pane {
                Some(pane) => {
                    let activity = super::sidebar::pane_state(pane);
                    if matches!(
                        activity,
                        crate::frame::model::State::Working | crate::frame::model::State::Needs
                    ) {
                        if !entry.worked {
                            entry.worked = true;
                            changed = true;
                        }
                    }
                    if pane.ended()
                        || (entry.worked
                            && matches!(
                                activity,
                                crate::frame::model::State::Idle
                                    | crate::frame::model::State::Exited
                            ))
                    {
                        RaceState::Finished
                    } else {
                        RaceState::Running
                    }
                }
                None => entry.state.clone(),
            };
            if entry.state != state {
                entry.state = state;
                changed = true;
            }
        }
        if changed {
            if let Err(reason) = crate::race::save_record(record) {
                eprintln!("Could not save a race update: {reason}");
            }
        }
    }
}

pub fn setup_failed(app: &mut App, folder: &str, reason: &str) {
    for record in &mut app.races.records {
        let mut changed = false;
        for entry in &mut record.entries {
            if entry.folder.eq_ignore_ascii_case(folder) && entry.state == RaceState::Starting {
                entry.state = RaceState::Failed;
                entry.failure = Some(reason.to_string());
                changed = true;
            }
        }
        if changed {
            if let Err(error) = crate::race::save_record(record) {
                eprintln!("Could not save a race update: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane::Kind;
    use dawsha_core::ids::SessionId;
    use dawsha_core::snapshot::{Cursor, Snapshot};

    #[test]
    fn a_restored_pane_matches_its_race_by_worktree_folder() {
        let snapshot = Snapshot {
            session: SessionId(7),
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 24,
            lines: Vec::new(),
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        };
        let mut pane = crate::pane::Pane::new(snapshot, Kind::Codex);
        pane.launch = Some(dawsha_supervisor::pane_env::Launch {
            pid: 0,
            started_at: 0,
            cwd: "C:/work/race-one/".into(),
        });
        let entry = RaceEntry {
            agent: "Codex".into(),
            kind: Kind::Codex,
            model: None,
            branch: "race/one".into(),
            folder: "c:/work/race-one".into(),
            state: RaceState::Starting,
            worked: false,
            failure: None,
            kept: false,
            files_changed: Vec::new(),
            lines_added: 0,
            lines_removed: 0,
            checks_passed: Vec::new(),
            elapsed_seconds: None,
            cost: None,
        };
        assert!(entry_matches_pane(&entry, &pane));
    }

    #[test]
    fn late_stats_are_rejected_after_switching_races_or_refreshing() {
        assert!(!stats_are_current(Some("race-b"), 8, "race-a", 7));
        assert!(!stats_are_current(Some("race-a"), 8, "race-a", 7));
        assert!(stats_are_current(Some("race-a"), 8, "race-a", 8));
    }
}
