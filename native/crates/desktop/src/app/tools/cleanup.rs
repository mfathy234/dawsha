//! The Clean up tab: looking, measuring one folder at a time, ticking, asking and deleting one item at a time.

use super::{ToolPage, ToolsMsg};
use crate::app::{App, Layout, Msg};
use crate::cleanup_rows::{bytes_of, lock_of, rows, Row};
use dawsha_cli::Reply;
use dawsha_core::message::Message;
use dawsha_workspace::leftovers::{
    delete_leftover, inside_folder, list_leftovers, measure, InUse, Leftover, Listing, Measured,
};
use iced::Task;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The space on one disk.
#[derive(Debug, Clone)]
pub struct Disk {
    pub name: String,
    pub free: u64,
    pub whole: u64,
}

/// What a delete did.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// One line for each row that went.
    pub deleted: Vec<String>,
    /// What stayed, and why.
    pub skipped: Vec<(String, String)>,
    pub freed: u64,
    pub branches: bool,
}

#[derive(Debug, Clone)]
struct Deleting {
    rows: Vec<Row>,
    /// Row number and item, in the order they go.
    queue: VecDeque<(usize, Leftover)>,
    failed: HashSet<usize>,
    report: Report,
}

/// Everything the tab keeps.
#[derive(Debug, Clone, Default)]
pub struct CleanupPage {
    pub listing: Listing,
    pub looking: bool,
    pub looked: Option<Instant>,
    /// The one project shown, when a project's menu opened the page.
    pub scope: Option<String>,
    pub sizes: HashMap<String, Measured>,
    to_measure: VecDeque<(String, bool)>,
    pub measuring: bool,
    stop: Arc<AtomicBool>,
    generation: u64,
    pub ticked: HashSet<String>,
    known: HashSet<String>,
    /// The rows the last question names.
    pub ask: Option<Vec<Row>>,
    deleting: Option<Deleting>,
    /// What is working now, for the delete that runs off the window's thread.
    live: Arc<Mutex<InUse>>,
    /// Session requests turned away, still to be answered.
    refused: Vec<u64>,
    pub report: Option<Report>,
    pub disks: Vec<Disk>,
    /// Item id to the name of the session that suggested it.
    pub suggested: HashMap<String, String>,
    /// The ids each project's sessions were told about.
    pub listed_ids: HashMap<String, HashSet<String>>,
}

/// What the tab's buttons and workers say.
#[derive(Debug, Clone)]
pub enum CleanupMsg {
    Look,
    Listed(u64, Box<Listing>, Vec<Disk>),
    Sized(u64, String, Option<Measured>),
    Stop,
    Tick(Vec<String>, bool),
    AllProjects,
    Ask,
    Cancel,
    Confirm,
    Deleted(Result<(), String>),
    /// A session's list is ready: the channel, its project, the ids and the reply.
    Replied(Sender<Reply>, String, Vec<String>, Value),
}

impl CleanupPage {
    pub fn deleting(&self) -> bool {
        self.deleting.is_some()
    }

    /// Whether a session starting in `cwd` would be inside a folder waiting to be deleted.
    fn queued(&self, cwd: &str) -> bool {
        self.deleting.as_ref().is_some_and(|deleting| {
            deleting
                .queue
                .iter()
                .any(|(_, item)| inside_folder(&item.path, cwd))
        })
    }

    fn shown(&self, item: &Leftover) -> bool {
        let Some(scope) = &self.scope else {
            return true;
        };
        let same = |other: &str| crate::recent::same(scope, other);
        same(&item.project)
            || (!item.repo.is_empty()
                && self
                    .listing
                    .repos
                    .iter()
                    .any(|(project, main)| same(project) && main == &item.repo))
    }

    /// The rows of the project or projects shown.
    pub fn rows(&self) -> Vec<Row> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |span| i64::try_from(span.as_secs()).unwrap_or(0));
        let shown = self.listing.items.iter().filter(|item| self.shown(item));
        rows(shown, &self.sizes, &self.suggested, now)
    }

    /// Takes a new listing: safe items seen for the first time start ticked, locked and gone ones lose their tick.
    fn take(&mut self, listing: Listing) {
        for item in &listing.items {
            if self.known.insert(item.id.clone()) && item.safe {
                self.ticked.insert(item.id.clone());
            }
        }
        let free: HashSet<&String> = listing
            .items
            .iter()
            .filter(|item| lock_of(item, &self.sizes).is_none())
            .map(|item| &item.id)
            .collect();
        self.ticked.retain(|id| free.contains(id));
        self.to_measure = listing
            .items
            .iter()
            .filter(|item| bytes_of(item, &self.sizes).is_none())
            .map(|item| (item.path.clone(), !item.repo.is_empty()))
            .collect();
        self.listing = listing;
    }
}

fn wrap(message: CleanupMsg) -> Msg {
    Msg::Tools(ToolsMsg::Cleanup(message))
}

fn folder_of(pane: &crate::pane::Pane) -> Option<String> {
    let launched = pane.launch.as_ref().map(|launch| launch.cwd.clone());
    launched.or_else(|| pane.folder.clone())
}

/// The folders something works in now.
pub(crate) fn in_use(app: &App) -> InUse {
    let sessions = app
        .panes
        .iter()
        .filter(|pane| pane.exit.is_none())
        .filter_map(folder_of)
        .chain(app.orchestrator.folders())
        .chain(app.setup_runs.iter().map(|run| run.cwd.clone()))
        .chain(app.pending_prompts.iter().map(|prompt| prompt.cwd.clone()))
        .collect();
    let runs = app
        .services
        .runtime
        .runs()
        .into_iter()
        .filter(|run| run.status.is_active())
        .flat_map(|run| [run.cwd, run.folder])
        .collect();
    let merged_heads = app
        .pr_watch
        .states
        .values()
        .filter(|state| state.phase == "merged" && !state.head_ref.is_empty())
        .map(|state| (state.head_ref.clone(), state.head_sha.clone()))
        .collect();
    InUse {
        sessions,
        runs,
        merged_heads,
    }
}

const BEING_DELETED: &str =
    "That folder is being deleted by Clean up, so no session was started there.";

/// Turns away a session that would start in a folder waiting to be deleted. Every start the window asks for comes
/// through here.
pub(crate) fn refuses(app: &mut App, message: &Message) -> bool {
    let (cwd, request) = match message {
        Message::Spawn { cwd, .. } => (cwd, None),
        Message::SpawnAsk { cwd, request, .. } => (cwd, Some(*request)),
        Message::SpawnAs { cwd, request, .. } => (cwd, *request),
        _ => return false,
    };
    if !app.tools.cleanup.queued(cwd) {
        return false;
    }
    app.tools.cleanup.refused.extend(request);
    app.status = BEING_DELETED.into();
    true
}

/// After each message: answers the turned away requests, and tells a running delete what is in use.
pub(crate) fn keep_current(app: &mut App) {
    for request in std::mem::take(&mut app.tools.cleanup.refused) {
        let session = None;
        crate::app::apply(app, Message::SpawnAskResult { request, session });
        app.status = BEING_DELETED.into();
    }
    if app.tools.cleanup.deleting() {
        publish(app);
    }
}

fn publish(app: &mut App) {
    let used = in_use(app);
    let live = &app.tools.cleanup.live;
    *live.lock().unwrap_or_else(PoisonError::into_inner) = used;
}

/// The drive or share a folder is on.
pub fn disk_of(folder: &str) -> String {
    match Path::new(folder).components().next() {
        Some(Component::Prefix(prefix)) => prefix.as_os_str().to_string_lossy().to_uppercase(),
        _ => "/".into(),
    }
}

fn disks(listing: &Listing) -> Vec<Disk> {
    let mut found: Vec<Disk> = Vec::new();
    for (project, _) in &listing.repos {
        let name = disk_of(project);
        if found.iter().any(|disk| disk.name == name) {
            continue;
        }
        if let Some((free, whole)) = dawsha_winsafe::disk::disk_space(Path::new(project)) {
            found.push(Disk { name, free, whole });
        }
    }
    found
}

/// Lists again. `fetch` asks the remotes first, for Look again only.
fn list(app: &mut App, fetch: bool) -> Task<Msg> {
    let mut projects = app.settings.project_folders();
    let busy = in_use(app);
    let page = &mut app.tools.cleanup;
    if let Some(scope) = &page.scope {
        if !projects.iter().any(|held| crate::recent::same(held, scope)) {
            projects.insert(0, scope.clone());
        }
    }
    page.stop.store(true, Ordering::Relaxed);
    page.stop = Arc::default();
    page.generation += 1;
    page.looking = true;
    page.measuring = false;
    page.ask = None;
    let generation = page.generation;
    crate::work::perform(
        async move {
            let listing = list_leftovers(&projects, &busy, fetch, None);
            let disks = disks(&listing);
            (Box::new(listing), disks)
        },
        move |(listing, disks)| wrap(CleanupMsg::Listed(generation, listing, disks)),
    )
}

/// Measures the next folder, on a thread of its own that stays out of the way.
fn measure_next(page: &mut CleanupPage) -> Task<Msg> {
    let Some((path, own_checkout)) = page.to_measure.pop_front() else {
        page.measuring = false;
        return Task::none();
    };
    page.measuring = true;
    let (stop, generation) = (page.stop.clone(), page.generation);
    let folder = PathBuf::from(&path);
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                dawsha_winsafe::process_cost::background_thread();
                measure(&folder, own_checkout, &|| stop.load(Ordering::Relaxed))
            })
            .join()
            .ok()
            .flatten()
        },
        move |found| wrap(CleanupMsg::Sized(generation, path, found)),
    )
}

fn sized(
    page: &mut CleanupPage,
    generation: u64,
    path: String,
    found: Option<Measured>,
) -> Task<Msg> {
    if generation != page.generation {
        return Task::none();
    }
    let found = found.unwrap_or(Measured {
        unreadable: true,
        ..Measured::default()
    });
    if found.lock().is_some() {
        for item in page.listing.items.iter().filter(|item| item.path == path) {
            page.ticked.remove(&item.id);
        }
    }
    page.sizes.insert(path, found);
    measure_next(page)
}

/// Stops measuring; what has no size loses its tick.
fn stop(page: &mut CleanupPage) {
    page.stop.store(true, Ordering::Relaxed);
    page.stop = Arc::default();
    page.generation += 1;
    page.measuring = false;
    page.to_measure.clear();
    for item in &page.listing.items {
        if bytes_of(item, &page.sizes).is_none() {
            page.ticked.remove(&item.id);
            // It starts ticked again once it can be measured.
            page.known.remove(&item.id);
        }
    }
}

/// The ticked rows, when every one of them has its size.
pub fn ready(rows: &[Row], ticked: &HashSet<String>) -> Option<Vec<Row>> {
    let chosen: Vec<Row> = rows
        .iter()
        .filter(|row| row.ticked(ticked))
        .cloned()
        .collect();
    let whole = !chosen.is_empty() && chosen.iter().all(|row| row.bytes.is_some());
    whole.then_some(chosen)
}

fn confirm(app: &mut App) -> Task<Msg> {
    let page = &mut app.tools.cleanup;
    let Some(rows) = page.ask.take() else {
        return Task::none();
    };
    if page.deleting.is_some() {
        return Task::none();
    }
    let queue = rows
        .iter()
        .enumerate()
        .flat_map(|(at, row)| row.items.iter().map(move |item| (at, item.clone())))
        .collect();
    page.report = None;
    page.deleting = Some(Deleting {
        rows,
        queue,
        failed: HashSet::new(),
        report: Report::default(),
    });
    delete_next(app)
}

/// Deletes the item at the front; what is in use stays current while it runs.
fn delete_next(app: &mut App) -> Task<Msg> {
    publish(app);
    let page = &mut app.tools.cleanup;
    let Some(deleting) = page.deleting.as_ref() else {
        return Task::none();
    };
    let Some((_, item)) = deleting.queue.front() else {
        return finish(app);
    };
    let item = item.clone();
    let live = page.live.clone();
    let Some(log) = crate::bridge::user_data_dir().map(|dir| dir.join("deleted-branches.log"))
    else {
        return Task::done(wrap(CleanupMsg::Deleted(Err(
            "Dawsha has no folder for its log.".into(),
        ))));
    };
    crate::work::perform(
        async move { delete_leftover(&item, &live, &log) },
        |result| wrap(CleanupMsg::Deleted(result)),
    )
}

fn deleted(app: &mut App, result: Result<(), String>) -> Task<Msg> {
    let page = &mut app.tools.cleanup;
    let Some(deleting) = page.deleting.as_mut() else {
        return Task::none();
    };
    let Some((at, item)) = deleting.queue.pop_front() else {
        return Task::none();
    };
    match result {
        Ok(()) => {
            deleting.report.freed += bytes_of(&item, &page.sizes).unwrap_or(0);
            deleting.report.branches |= item.path.is_empty();
            page.sizes.remove(&item.path);
        }
        Err(why) => {
            deleting.failed.insert(at);
            let name = if item.path.is_empty() {
                item.name.clone()
            } else {
                item.path.clone()
            };
            deleting.report.skipped.push((name, why));
            // What is left of it is measured again.
            page.sizes.remove(&item.path);
        }
    }
    delete_next(app)
}

fn finish(app: &mut App) -> Task<Msg> {
    let page = &mut app.tools.cleanup;
    let Some(mut deleting) = page.deleting.take() else {
        return Task::none();
    };
    deleting.report.deleted = deleting
        .rows
        .iter()
        .enumerate()
        .filter(|(at, _)| !deleting.failed.contains(at))
        .map(|(_, row)| row.line())
        .collect();
    let news = crate::app::news::cleanup_news(&deleting.report, crate::services::now_millis());
    page.report = Some(deleting.report);
    crate::app::news::tell(app, news);
    list(app, false)
}

fn look_again(app: &mut App) -> Task<Msg> {
    let page = &mut app.tools.cleanup;
    if page.deleting.is_some() {
        return Task::none();
    }
    page.sizes.clear();
    page.report = None;
    list(app, true)
}

/// Opens the tab for the project in `scope`, or for all, with a fresh list.
pub(crate) fn open(app: &mut App, scope: Option<String>) -> Task<Msg> {
    let shown = crate::app::update(app, Msg::SetLayout(Layout::Tools));
    app.tools.page = ToolPage::Cleanup;
    app.tools.cleanup.scope = scope;
    if app.tools.cleanup.deleting.is_some() {
        return shown;
    }
    app.tools.cleanup.report = None;
    Task::batch([shown, list(app, false)])
}

/// The tab was chosen: the first time, it looks.
pub(super) fn selected(app: &mut App) -> Task<Msg> {
    let page = &app.tools.cleanup;
    if page.looked.is_none() && !page.looking {
        return list(app, false);
    }
    Task::none()
}

pub(super) fn update(app: &mut App, message: CleanupMsg) -> Task<Msg> {
    let page = &mut app.tools.cleanup;
    match message {
        CleanupMsg::Look => return look_again(app),
        CleanupMsg::Listed(generation, listing, disks) => {
            if generation == page.generation {
                page.looking = false;
                page.looked = Some(Instant::now());
                page.disks = disks;
                page.take(*listing);
                return measure_next(page);
            }
        }
        CleanupMsg::Sized(generation, path, found) => return sized(page, generation, path, found),
        CleanupMsg::Stop => stop(page),
        CleanupMsg::Tick(ids, on) => {
            // Choosing again leaves the summary of the last delete.
            page.report = None;
            for id in ids {
                if on {
                    page.ticked.insert(id);
                } else {
                    page.ticked.remove(&id);
                }
            }
        }
        CleanupMsg::AllProjects => page.scope = None,
        CleanupMsg::Ask => page.ask = ready(&page.rows(), &page.ticked),
        CleanupMsg::Cancel => page.ask = None,
        CleanupMsg::Confirm => return confirm(app),
        CleanupMsg::Deleted(result) => return deleted(app, result),
        CleanupMsg::Replied(reply, project, ids, value) => {
            page.listed_ids.insert(project, ids.into_iter().collect());
            crate::app::session_tools::answer(app, &reply, Ok(value));
        }
    }
    Task::none()
}
